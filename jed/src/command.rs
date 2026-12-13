//! Every user action is a named command; keybindings and the palette go through these.

use ExplorerCommand as X;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    /// Toggles between first non-blank and line start.
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
    PageUp,
    PageDown,
}

impl Motion {
    pub const ALL: [Motion; 12] = [
        Motion::Left,
        Motion::Right,
        Motion::Up,
        Motion::Down,
        Motion::WordLeft,
        Motion::WordRight,
        Motion::LineStart,
        Motion::LineEnd,
        Motion::DocStart,
        Motion::DocEnd,
        Motion::PageUp,
        Motion::PageDown,
    ];
}

/// Which way column (box) select moves the box's moving corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnMotion {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
}

impl ColumnMotion {
    pub const ALL: [ColumnMotion; 6] = [
        ColumnMotion::Left,
        ColumnMotion::Right,
        ColumnMotion::Up,
        ColumnMotion::Down,
        ColumnMotion::PageUp,
        ColumnMotion::PageDown,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Move {
        motion: Motion,
        select: bool,
    },
    DeleteLeft,
    DeleteRight,
    DeleteWordLeft,
    DeleteWordRight,
    DeleteToLineStart,
    InsertNewline,
    InsertTab,
    SelectAll,
    /// Esc: drop extra cursors, then clear the selection.
    CancelSelection,
    /// Cmd+D: select the word under the cursor, then add a selection at the next match.
    AddNextMatch,
    /// Cmd+Shift+L: a selection at every match of the selection (or the word under the cursor).
    SelectAllMatches,
    /// Cmd+Alt+D: move the newest selection to the next match.
    SkipToNextMatch,
    /// Cmd+U: undo the last selection change (separate from text undo).
    CursorUndo,
    /// Cmd+Alt+Up / Down: a copy of every cursor on the line above / below, same column.
    AddCursorAbove,
    AddCursorBelow,
    /// Shift+Alt+I: a cursor at the end of every line each selection covers.
    CursorsAtLineEnds,
    /// Cmd+Shift+Alt+arrows / PageUp / PageDown: grow or shrink a box selection.
    ColumnSelect(ColumnMotion),
    /// Alt+Up / Down: move the lines of every selection.
    MoveLinesUp,
    MoveLinesDown,
    /// Shift+Alt+Up / Down: duplicate the lines of every selection; the selection goes with
    /// the lower copy when copying down.
    CopyLinesUp,
    CopyLinesDown,
    /// Cmd+/: toggle the line comment on the lines of every selection.
    CommentLine,
    /// Cmd+Shift+K: delete the lines of every selection.
    DeleteLine,
    /// Cmd+L: select the lines of every selection (again: the next line too).
    SelectLine,
    /// Ctrl+J (macOS): join each selection's lines with the next line.
    JoinLines,
    /// Cmd+Enter / Cmd+Shift+Enter: a new line below / above every selection's lines.
    InsertLineBelow,
    InsertLineAbove,
    /// Cmd+]: indent the lines of every selection by one level (Tab over lines does too).
    IndentLines,
    /// Cmd+[ / Shift+Tab: outdent the lines of every selection by one level.
    OutdentLines,
    Undo,
    Redo,
    /// Copy / cut the selections, or the whole line when they're all empty.
    Copy,
    Cut,
    /// Paste from the system clipboard. On macOS Cmd+V stays with the terminal (bracketed paste).
    Paste,
    Save,
    /// "File: Save As…": prompts for a path and moves the buffer to it (not in single file mode).
    SaveAs,
    /// "File: Save All": every dirty buffer; untitled ones ask for a path one at a time.
    SaveAll,
    /// "File: Copy Path of Active File": the active file's absolute path to the clipboard.
    CopyPath,
    /// "File: Copy Relative Path of Active File": the active file's path relative to the workspace
    /// root (the absolute path when it isn't inside it) to the clipboard.
    CopyRelativePath,
    /// "File: Reveal in Finder": the active file in the system file manager.
    RevealInFinder,
    Quit,
    /// "Window: New Window": jed-gui picks a folder and opens it in a new window (the terminal UI
    /// says it is only in jed-gui).
    NewWindow,
    /// "Window: Close Window": the whole workspace, asking about unsaved files (jed-gui only).
    CloseWindow,
    CloseTab,
    /// "View: Close Other Editors in Group": every tab of the active group but the active one
    /// (the tab context menu's Close Others); unsaved files are asked about one by one.
    CloseOtherTabs,
    /// "View: Close All Editors in Group": every tab of the active group (the tab context menu's
    /// Close All); unsaved files are asked about one by one.
    CloseAllTabs,
    /// "View: Close Saved Editors in Group": every tab of the active group but those showing an
    /// unsaved buffer (diff, hex and shell tabs close too, as in Close All); never asks.
    CloseSavedTabs,
    /// Go to the Nth tab of the active group (1..=9; 9 = the last).
    OpenTab(u8),
    ReopenClosedTab,
    NextTab,
    PrevTab,
    ToggleSidebar,
    FocusExplorer,
    /// Focus editor group N (1-based, reading order); one past the last splits right.
    FocusGroup(u8),
    /// Focus terminal-area group N (1-3, left to right; Cmd+T / Y / U), on its active tab. Nothing
    /// while the area is hidden or has fewer groups.
    FocusTerminal(u8),
    /// Focus the next / previous group in reading order, wrapping.
    FocusNextGroup,
    FocusPreviousGroup,
    SplitRight,
    SplitDown,
    /// Move the active tab into the next group in reading order (a new group split right when
    /// there's none) or the previous one; a group left empty closes.
    MoveTabToNextGroup,
    MoveTabToPreviousGroup,
    /// Move the active tab one place left / right in its group (no wrap).
    MoveTabLeft,
    MoveTabRight,
    Explorer(ExplorerCommand),
    /// Command palette: every command, with its binding.
    ShowCommands,
    /// The keyboard cheat sheet overlay (`cheatsheet.rs`).
    CheatSheet,
    /// Quick open a file (fuzzy).
    QuickOpen,
    GoToLine,
    /// "Go to Symbol in Editor…": quick open's `@` mode (`symbols.rs`, `app/symbol_pick.rs`).
    GoToSymbol,
    /// "Go to Symbol in Workspace…": quick open's `#` mode (`app/workspace_symbol_pick.rs`); no key.
    GoToWorkspaceSymbol,
    ManageWorkspaceTrust,
    OpenLogFile,
    SetLogLevel,
    /// "Help: About": the version and the third-party notices in a read-only tab.
    About,
    /// Open `~/.config/jed/settings.toml` (created from a template if missing).
    OpenUserSettings,
    /// Open the workspace's `.workspace` (created from a commented template if missing).
    OpenWorkspaceSettings,
    /// "Preferences: Keyboard Shortcuts": the shortcuts view (`keys.rs`).
    KeyboardShortcuts,
    /// Keys inside the palette.
    Palette(PaletteCommand),
    /// Cmd+F: open the find widget (seeded from the selection or the word under the cursor).
    OpenFind,
    /// Cmd+Alt+F (Ctrl+H on Linux): open it with the replace input.
    OpenReplace,
    /// The find widget's commands.
    Find(FindCommand),
    /// Cmd+Shift+F: show the Search view and focus its query, seeded with the selection.
    FindInFiles,
    /// The Search view's commands.
    Search(SearchCommand),
    /// Cmd+J: show (and focus) or hide the bottom panel.
    TogglePanel,
    /// Cmd+Shift+M: show and focus the Problems list, or hide the panel when it has the keys.
    ToggleProblems,
    /// The Problems list's commands, and next / previous problem.
    Problems(ProblemsCommand),
    /// Show the language server's hover for the cursor's position (VS Code's Cmd+K Cmd+I).
    ShowHover,
    /// F12: go to the definition of the symbol at the cursor (several: the Locations list).
    RevealDefinition,
    /// The Locations list's commands (the bottom panel's "LOCATIONS" tab).
    Locations(LocationsCommand),
    /// Ctrl+Space: ask the language server for completions at the cursor.
    TriggerSuggest,
    /// The completion list's keys (only while it's shown).
    Suggest(SuggestCommand),
    /// Cmd+Shift+Space: ask the language server for the signature help at the cursor
    /// (`app/signature.rs`).
    TriggerParameterHints,
    /// The signature popup's keys (`Context::ParameterHints`, with several overloads).
    Signature(SignatureCommand),
    /// Cmd+. (Ctrl+. on Linux): the code actions (quick fixes first) for the cursor / selection,
    /// in a list at the cursor.
    QuickFix,
    /// The code action list's keys (only while it's shown).
    CodeActions(CodeActionCommand),
    ContextMenu(ContextMenuCommand),
    /// Shift+F12: the references to the symbol at the cursor, in the Locations list.
    GoToReferences,
    /// F2 in the editor: rename the symbol at the cursor across the workspace (a prompt).
    RenameSymbol,
    /// Shift+Alt+F (Linux: Ctrl+Shift+I): format the whole file with the language server.
    FormatDocument,
    /// Alt+O: open the active C / C++ file's header or source (clangd's
    /// `textDocument/switchSourceHeader`, else a same-stem file in its folder).
    SwitchHeaderSource,
    /// The active file as it is on disk replaces the buffer's text (one undo step; unsaved
    /// edits too): the changed-on-disk banner's "Reload".
    ReloadFromDisk,
    /// The banner's "Keep Mine": keep the buffer's edits over the file changed on disk; the next
    /// save overwrites it.
    KeepMine,
    /// Stages the change the gutter shows on the cursor's line (from the file on disk, after
    /// saving the buffer).
    StageHunk,
    /// Unstages the staged change (index against HEAD) at the cursor's line.
    UnstageHunk,
    /// In an unstaged diff view (Index ↔ Working Tree): the change at the cursor back to the
    /// index's text in the working tree (the open buffer, one undo step, or the file on disk).
    RevertHunk,
    /// `git.stageSelectedRanges` (unbound): stages just the changed lines the selections touch
    /// (a text tab; saved first, as `StageHunk`).
    StageSelectedRanges,
    /// `git.unstageSelectedRanges`: takes back just those changed lines from the index.
    UnstageSelectedRanges,
    /// `git.revertSelectedRanges`: puts the index's lines back for those changes in the buffer
    /// (one undo step, unsaved).
    RevertSelectedRanges,
    /// Alt+F5 / Shift+Alt+F5 (F7 / Shift+F7 in a diff tab): the cursor to the next / previous
    /// change in the gutter, or in the diff view.
    NextChange,
    PreviousChange,
    /// The diff view of the active file on disk against its buffer (the changed-on-disk
    /// banner's Show Diff).
    CompareWithSaved,
    /// "File: Compare Active File With…": a picker of the open texts and the workspace's files;
    /// the pick on the left, the active buffer on the right, in a diff tab.
    CompareActiveFileWith,
    /// "File: Compare Open Editors…": two open texts picked in turn (left, right).
    CompareOpenEditors,
    /// In a compare tab: the change at the cursor moved to the right / left side (the other side's
    /// lines replace it there, one undo step in that side's buffer).
    ApplyChangeToRight,
    ApplyChangeToLeft,
    /// The diff view of the active file's unstaged changes (staged ones if it has only those).
    OpenChange,
    /// Switches between a diff tab and its file: from a diff tab, the file at the cursor's line
    /// (the diff header's Open File button); from a file, its diff tab in the group, else its
    /// changes as `OpenChange`, at the cursor's line.
    ToggleChanges,
    /// Stages / unstages the active file's changes (all of them; from disk after saving).
    StageFile,
    UnstageFile,
    /// Stages / unstages every changed file (the Source Control view's section buttons).
    StageAll,
    /// Discards the active file's working tree changes (the selected row in Source Control): the
    /// index's text back, after a confirm; an untracked file goes to the Trash.
    DiscardChanges,
    /// Discards every change in the Source Control view's Changes section (its header button).
    DiscardAll,
    /// Resolves the active file's merge conflicts (the selected Merge Changes row in Source
    /// Control) by taking one side whole — ours (the index's stage 2) or theirs (stage 3) — on
    /// disk and staging it as resolved (`git checkout --ours|--theirs -- path && git add path`).
    ResolveOurs,
    ResolveTheirs,
    UnstageAll,
    /// "Git: Refresh" (unbound; the Source Control view's `↻`): reads the git status again
    /// regardless of what the file watcher saw, and checks every open file against disk.
    ScmRefresh,
    /// Ctrl+Shift+G: shows the Source Control view and gives it the keys.
    FocusScm,
    /// The Source Control view's list (`Context::Scm`).
    Scm(ScmCommand),
    /// A merge conflict's accept commands: at the conflicts the selections touch, or at every
    /// conflict in the file (`AcceptAll*`).
    Merge(MergeCommand),
    /// The spell checker's commands (palette only; no default keys).
    Spell(SpellCommand),
    /// The Explorer view's "Git History" section (`Context::GitHistory`).
    GitHistory(GitHistoryCommand),
    /// The Explorer's "File History" section's keys (`Context::FileHistory`).
    FileHistory(FileHistoryCommand),
    /// A commit tab (`Context::Commit`): opening a stat row's diff.
    Commit(CommitCommand),
    /// The active file's history entries in the palette; picking one compares it with the
    /// buffer (a diff tab).
    ShowFileHistory,
    /// On a history diff tab: its entry replaces the buffer's text (one undo step, not saved).
    /// Elsewhere: the history picker, whose pick is restored.
    RestoreFileHistory,
    /// "File History: Compare": the active file's entries in the palette, one compared in a diff tab.
    CompareFileHistory,
    /// "File History: Open": the active file's entries in the palette, one opened in a read-only
    /// tab (`Buffer::version`).
    OpenFileHistory,
    RestoreFileHistorySelection,
    /// "Git: Open File at Commit": the file's full text in a commit as a read-only tab
    /// (`Buffer::version`): from a commit diff tab the commit it shows, from a commit tab the
    /// cursor's stat row. Anywhere else a message.
    OpenFileAtCommit,
    /// "Run Task": a picker of the task templates; picking one runs it in a new panel tab.
    RunTask,
    /// "Tasks: Select Environment": a picker of the environments (or none); the picked one fills
    /// the `{{NAME}}`s in task commands.
    SelectEnvironment,
    /// "Terminal: New Shell": the user's `$SHELL` in a new tab of the terminal area.
    NewShell,
    /// "Claude: New Session": a new shell tab that starts with `claude` typed at its prompt.
    ClaudeNewSession,
    /// "Terminal: Move Terminal into Editor Area": the terminal area's active terminal into the active editor group.
    MoveTerminalToEditor,
    /// "Terminal: Move Terminal into Terminal Area": the active editor group's shell tab into the
    /// terminal area.
    MoveTerminalToArea,
    /// "Terminal: Install Shell Integration": the snippet's path and the line that sources it in
    /// the shell's init file; Copy, or append it to the file.
    InstallShellIntegration,
    /// Kills the shown task tab's run (else the newest running one).
    KillTask,
    /// Closes the shown task tab, killing its run if it still runs.
    CloseTask,
    /// A task tab's keys (`Context::Task`): scrolling, back to the editor.
    Task(TaskCommand),
    /// A shell tab's keys (`Context::Shell`): scrolling through its scrollback.
    Shell(ShellCommand),
    /// The terminal search bar (Cmd+F over a shell or task tab; `Context::TermSearch` while open).
    TermSearch(TermSearchCommand),
    /// "Open Recent Workspace" (Ctrl+R): a picker of recent workspaces; picking one opens it in
    /// another jed (jed never switches its own workspace).
    OpenRecentWorkspace,
    /// "View: Toggle Render Whitespace": whitespace drawn as `·` / `→` off, or back to the
    /// `render_whitespace` setting (`all` when that is `none`); for the session only.
    ToggleRenderWhitespace,
    /// "View: Toggle Word Wrap": long lines wrap at the editor's width, or back to the
    /// `word_wrap` setting; for the session only.
    ToggleWordWrap,
    /// "Indent Using Spaces": a picker of sizes 1–8 (the current one marked); picking one makes
    /// the active buffer indent with that many spaces (`Buffer::indentation`, every view of it).
    IndentUsingSpaces,
    /// "Indent Using Tabs": the same picker; picking one makes the active buffer indent with
    /// tabs drawn that wide.
    IndentUsingTabs,
    /// "Change Tab Display Size": the same picker; picking one changes only how wide the active
    /// buffer's tabs are drawn (`Buffer::tab_display`; with spaces the indent size stays).
    ChangeTabDisplaySize,
    /// "Detect Indentation from Content": guesses the active buffer's indentation from its text
    /// as it is now, dropping any chosen one.
    DetectIndentation,
    /// "Convert Indentation to Spaces": every line's leading whitespace in the active buffer
    /// rewritten as spaces at its tab width (`indentation::convert`, one undo step); the buffer
    /// then indents with spaces of its indent size.
    ConvertIndentationToSpaces,
    /// "Convert Indentation to Tabs": the same as tabs (and the spaces left over); the buffer
    /// then indents with tabs.
    ConvertIndentationToTabs,
    /// "View: Reopen as Hex": the active file's bytes on disk in a hex tab, read only, in place
    /// of its text tab (refused while the buffer has unsaved edits).
    ReopenAsHex,
    /// "Markdown: Open Preview to the Side": a read-only rendered preview of the active Markdown
    /// tab in the group to the right (the source keeps the focus); one preview per source: again
    /// focuses it. Anything but a Markdown text tab: a notice.
    OpenMarkdownPreview,
    /// "View: Reopen as Text": a hex tab's file in a text tab in its place, unless it's binary.
    ReopenAsText,
    /// "View: Reopen as Image": a hex tab's file in an image tab in its place (a file that
    /// decodes).
    ReopenAsImage,
    /// "Image: Zoom In" / "Zoom Out": the next / previous level (10 % … 1600 %).
    ImageZoomIn,
    ImageZoomOut,
    /// "Image: Zoom to Fit" (never past 100 %) / "Image: Actual Size" (100 %).
    ImageZoomFit,
    ImageActualSize,
    /// "Hex: Toggle Data Inspector": shows / hides the data inspector panel on hex tabs.
    HexToggleInspector,
    /// "Hex: Toggle Byte Order": the inspector reads little- or big-endian.
    HexToggleByteOrder,
    /// "Hex: Cycle Byte Grouping": the hex column's groups of 1, 2, 4, 8 bytes, then 1 again.
    HexCycleGrouping,
    /// "Hex: Copy Value": the clicked / highlighted inspector row's value.
    HexCopyValue,
    /// "Hex: Follow Pointer": the u32 (u64: an 8-byte selection or a 64-bit inspector row) at the cursor, as an offset to go to.
    HexFollowPointer,
    /// "Hex: Copy As…": a quick pick of formats for the selection (else the cursor's byte).
    HexCopyAs,
    /// "File: New Untitled File": a new empty tab "Untitled-N" (the lowest free N) with no
    /// path, Plain Text.
    NewUntitledFile,
    /// "Change Language Mode": a picker of every language for the active buffer; picking one
    /// overrides detection until the buffer closes.
    ChangeLanguageMode,
    /// "Git: Toggle Inline Blame": the primary cursor line's blame after its text (off at
    /// start; for the session only).
    ToggleBlame,
    /// "Go Back": the place before the last jump (the navigation history, `navigation.rs`).
    NavBack,
    /// "Go Forward": the place the last "Go Back" left.
    NavForward,
    /// "Tools: Open Log": a picker of the tools with a log; picking one opens (or shows) its
    /// read-only log tab in the active group.
    OpenToolLog,
    /// "Tools: Clear Log": empties the active log tab's tool's log.
    ClearToolLog,
    /// "Tools: Show" (Cmd+Shift+U, VS Code's Output): shows the Tools view and gives it the keys.
    ShowTools,
    /// The Tools view's list (`Context::Tools`).
    Tools(ToolsCommand),
    /// "Code Review: Show" (unbound): shows the Code Review panel and gives it the keys.
    ShowReview,
    /// "Code Review: Refresh" (unbound): looks the merge request up again.
    ReviewRefresh,
    /// "Code Review: Switch Merge Request" (unbound): the next open merge request of the branch.
    ReviewSwitch,
    /// "Code Review: Next Thread" (unbound): in a review diff, the caret to the next comment
    /// thread (wrapping).
    ReviewNextThread,
    /// "Code Review: Previous Thread" (unbound).
    ReviewPrevThread,
    /// "Code Review: Add Comment" (unbound): a comment box under the selected lines of a review
    /// diff.
    ReviewComment,
    /// "Code Review: Comment as Draft" (Ctrl+Enter / Alt+Enter in `Context::Composer`).
    ReviewSaveComment,
    /// "Code Review: Cancel Comment" (Esc in `Context::Composer`).
    ReviewCancelComment,
    /// "Code Review: Comment Now" (unbound): posts the open reply box's text at once, without the
    /// pending review (the box's second button).
    ReviewCommentNow,
    /// "Code Review: Edit Draft" (unbound): the draft at the caret, or the PENDING list's selected
    /// one, in the comment box again.
    ReviewEditDraft,
    /// "Code Review: Delete Draft" (unbound): likewise.
    ReviewDeleteDraft,
    /// "Code Review: Submit Review (Comment)" (unbound): posts the drafts that aren't held back,
    /// with a Comment verdict. Needs local HEAD to be the merge request's head.
    ReviewSubmitComment,
    /// "Code Review: Submit Review (Approve)" (unbound).
    ReviewSubmitApprove,
    /// "Code Review: Submit Review (Request Changes)" (unbound).
    ReviewSubmitRequestChanges,
    /// "Code Review: Reply" (unbound): the comment box as a reply to the thread under the caret
    /// (or the selected CONVERSATIONS row); Ctrl+Enter posts it at once.
    ReviewReply,
    /// "Code Review: Resolve / Unresolve Thread" (unbound): toggles the same thread.
    ReviewResolve,
    /// Collapses or expands the Code Review panel's FILES section.
    ReviewToggleFiles,
    /// "Code Review: Edit Comment" (unbound): your last comment in that thread, in the box.
    ReviewEditComment,
    /// "Code Review: Delete Comment" (unbound): your last comment in that thread.
    ReviewDeleteComment,
    /// "Code Review: Apply Suggestion" (unbound): the first suggestion in that thread replaces its
    /// lines in the file's buffer (one undo step; refused when the lines changed). Nothing is
    /// committed, saved or resolved.
    ReviewApplySuggestion,
    /// "Code Review: Insert Suggestion" (unbound): while a comment box is open, a suggestion
    /// fence round the diff's lines it is on.
    ReviewInsertSuggestion,
    /// A formatting button of the comment box.
    ReviewFormat(crate::comment_format::Style),
    /// "Code Review: Open Thread" (unbound): the selected thread's tab (its code and comments), whatever its placement.
    ReviewOpenThread,
    /// "Code Review: Open Conversation" (unbound): the merge request's conversation tab (its description and comments).
    ReviewOpenConversation,
    ReviewOpenOnForge,
    ReviewWithdraw,
    /// "Code Review: Discard Review" (unbound): deletes the pending review on the forge (asks first).
    ReviewDiscardPending,
    ReviewCopyLink,
    ReviewCommentOnMergeRequest,
    /// The Code Review panel's list (`Context::Review`).
    Review(ReviewCommand),
    /// "Tools: Toggle Protocol Trace": the selected (or the active file's) language server's
    /// JSON-RPC messages into its log, or off again.
    ToggleToolTrace,
    /// "Tools: Restart Server": stops the selected (or the active file's) language server and
    /// starts it again, also one that failed.
    RestartServer,
    /// "Languages: Rebuild Syntax Plugins": rebuilds every syntax plugin's grammar from its
    /// `src/`, one after the other in the background.
    RebuildSyntaxPlugins,
}

/// The Tools view's list (`Context::Tools`, while it has the keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolsCommand {
    /// The selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter: the selected tool's log tab (a task run: its panel tab), focused.
    Open,
    /// Esc: back to the editor.
    FocusEditor,
}

/// The Code Review panel's file list (`Context::Review`, while it has the keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewCommand {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter: selects the row (the file's review tab comes with the diff tabs).
    Open,
    /// Space: marks the file viewed, or not.
    ToggleViewed,
    /// Esc: back to the editor.
    FocusEditor,
    /// Delete: the selected PENDING draft goes.
    Delete,
}

impl ReviewCommand {
    pub const ALL: [ReviewCommand; 10] = [
        ReviewCommand::Delete,
        ReviewCommand::Up,
        ReviewCommand::Down,
        ReviewCommand::PageUp,
        ReviewCommand::PageDown,
        ReviewCommand::First,
        ReviewCommand::Last,
        ReviewCommand::Open,
        ReviewCommand::ToggleViewed,
        ReviewCommand::FocusEditor,
    ];
}

impl ToolsCommand {
    pub const ALL: [ToolsCommand; 8] = [
        ToolsCommand::Up,
        ToolsCommand::Down,
        ToolsCommand::PageUp,
        ToolsCommand::PageDown,
        ToolsCommand::First,
        ToolsCommand::Last,
        ToolsCommand::Open,
        ToolsCommand::FocusEditor,
    ];
}

/// A task tab in the bottom panel (`Context::Task`, while it has the keys); keys bound to
/// nothing go to the task's terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskCommand {
    /// Through the scrollback: a line, a page, the oldest output, the live screen.
    ScrollUp,
    ScrollDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    /// Cmd+K: blank the screen and empty the scrollback; the program is untouched.
    Clear,
    /// Esc: back to the editor; the panel stays.
    FocusEditor,
}

impl TaskCommand {
    pub const ALL: [TaskCommand; 8] = [
        TaskCommand::ScrollUp,
        TaskCommand::ScrollDown,
        TaskCommand::PageUp,
        TaskCommand::PageDown,
        TaskCommand::Top,
        TaskCommand::Bottom,
        TaskCommand::Clear,
        TaskCommand::FocusEditor,
    ];
}

/// A shell tab (`Context::Shell`, while it has the keys); keys bound to nothing go to the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellCommand {
    /// Through the scrollback: a line, a page, the oldest output, the live screen.
    ScrollUp,
    ScrollDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    /// Cmd+K: blank the screen and empty the scrollback; the program is untouched.
    Clear,
}

impl ShellCommand {
    pub const ALL: [ShellCommand; 7] = [
        ShellCommand::ScrollUp,
        ShellCommand::ScrollDown,
        ShellCommand::PageUp,
        ShellCommand::PageDown,
        ShellCommand::Top,
        ShellCommand::Bottom,
        ShellCommand::Clear,
    ];
}

/// Searching a shell or task tab's output, scrollback included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TermSearchCommand {
    /// Opens the bar (or selects its query when open).
    Open,
    /// The next match towards the newest output, wrapping.
    Next,
    /// The previous match towards the oldest output, wrapping.
    Previous,
    ToggleCase,
    /// Closes the bar, back to the terminal.
    Close,
}

impl TermSearchCommand {
    pub const ALL: [TermSearchCommand; 5] = [
        TermSearchCommand::Open,
        TermSearchCommand::Next,
        TermSearchCommand::Previous,
        TermSearchCommand::ToggleCase,
        TermSearchCommand::Close,
    ];
}

/// Focus-group commands listed in the palette and accepted in keybindings (as VS Code: 1 to 8).
const PALETTE_GROUPS: u8 = 8;

/// Terminal-area groups with a focus command.
pub const TERMINAL_GROUPS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExplorerCommand {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Collapse, or go to the parent.
    Left,
    /// Expand, or step into.
    Right,
    /// Open a file and focus it; toggle a folder.
    Open,
    /// Open a file but keep focus in the explorer.
    Preview,
    NewFile,
    NewFolder,
    Rename,
    Delete,
    /// "File History: Show" for the selected file (also in a file row's right-click menu).
    ShowHistory,
    /// "Find in Folder…": the Search view with the selected folder as its files to include
    /// (also in a folder row's right-click menu).
    FindInFolder,
    /// "Explorer: Copy Path": the selected row's absolute path.
    CopyPath,
    /// "Explorer: Copy Relative Path": the selected row's path from the root, `/`-separated.
    CopyRelativePath,
    /// "Explorer: Reveal in Finder": the selected row in the system file manager.
    RevealInFinder,
    /// "Explorer: Reveal Active File": expand to and select the active file's row, focusing the explorer.
    RevealActive,
    /// "Explorer: Collapse Folders": every folder closed, the selection on its top-level row.
    CollapseAll,
}

impl ExplorerCommand {
    pub const ALL: [ExplorerCommand; 21] = [
        X::Up,
        X::Down,
        X::PageUp,
        X::PageDown,
        X::First,
        X::Last,
        X::Left,
        X::Right,
        X::Open,
        X::Preview,
        X::NewFile,
        X::NewFolder,
        X::Rename,
        X::Delete,
        X::ShowHistory,
        X::FindInFolder,
        X::CopyPath,
        X::CopyRelativePath,
        X::RevealInFinder,
        X::RevealActive,
        X::CollapseAll,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteCommand {
    Next,
    Previous,
    PageDown,
    PageUp,
    /// Run, open or pick the selected row.
    Accept,
    Close,
}

impl PaletteCommand {
    pub const ALL: [PaletteCommand; 6] = [
        PaletteCommand::Next,
        PaletteCommand::Previous,
        PaletteCommand::PageDown,
        PaletteCommand::PageUp,
        PaletteCommand::Accept,
        PaletteCommand::Close,
    ];
}

/// The find / replace widget. Next / previous and the toggles also work from the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FindCommand {
    /// Select the next / previous match, wrapping.
    Next,
    Previous,
    ToggleCase,
    ToggleWholeWord,
    ToggleRegex,
    /// The byte search's mode on a hex tab: hex digit pairs or ASCII text (inert on a text tab).
    ToggleHex,
    /// Alt+Enter: a selection at every match.
    SelectAllMatches,
    /// Replace the selected match and go to the next one.
    ReplaceOne,
    /// Replace every match, as one undo step.
    ReplaceAll,
    /// Tab: between the find and replace inputs.
    SwitchField,
    /// Esc: close the widget, back to the editor.
    Close,
    /// Up / Down in the find input: step through the earlier queries (not in the replace input).
    HistoryOlder,
    HistoryNewer,
}

impl FindCommand {
    pub const ALL: [FindCommand; 13] = [
        FindCommand::Next,
        FindCommand::Previous,
        FindCommand::ToggleCase,
        FindCommand::ToggleWholeWord,
        FindCommand::ToggleRegex,
        FindCommand::ToggleHex,
        FindCommand::SelectAllMatches,
        FindCommand::ReplaceOne,
        FindCommand::ReplaceAll,
        FindCommand::SwitchField,
        FindCommand::Close,
        FindCommand::HistoryOlder,
        FindCommand::HistoryNewer,
    ];
}

/// The Search view (M7): its query input, its results list, and stepping through results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchCommand {
    ToggleCase,
    ToggleRegex,
    /// Enter: search again now (no debounce), e.g. after editing a file.
    Refresh,
    /// Esc: back to the editor; the results stay.
    FocusEditor,
    /// Down in the query: the results list takes the keys.
    FocusResults,
    /// The list's selection: a row up (from the first row, back to the query) / down, a page,
    /// the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter in the list: open the selected match (a file row: its first) and focus the editor.
    Open,
    /// F4 / Shift+F4 from anywhere: open the next / previous match, focus where it was.
    NextResult,
    PreviousResult,
    /// The `…` button: show / hide the files to include / exclude inputs.
    ToggleDetails,
    /// Tab / Shift+Tab: the next / previous of the query, include and exclude inputs and the
    /// results list.
    NextInput,
    PreviousInput,
    ToggleWholeWord,
    /// The `Ig` button: also search files .gitignore (and friends) leaves out.
    ToggleIgnored,
    /// Left / Right in the list: collapse / expand the selected file (Left on a line: its file's
    /// row; Right on an expanded file: its first line).
    Collapse,
    Expand,
    /// Every file's matches hidden / shown (palette).
    CollapseAll,
    ExpandAll,
    /// Delete in the list: drop the selected match line or file from the results.
    Dismiss,
    /// The `▸` toggle left of the query: show / hide the replace input.
    ToggleReplace,
    /// Cmd+Shift+H: show the Search view with the replace input, seeded as Find in Files is.
    ReplaceInFiles,
    /// Cmd+Shift+1 in the list (or a row's replace button): replace the selected line's matches,
    /// or a file row's every match (while the replace input shows).
    ReplaceOne,
    /// Cmd+Alt+Enter (or the button beside the replace input): replace every result not
    /// dismissed, asking first when it touches more than one file.
    ReplaceAll,
    /// Up / Down in the query input: step through the earlier searches (Down past the newest
    /// goes back to the draft, then to the results list).
    HistoryOlder,
    HistoryNewer,
}

impl SearchCommand {
    pub const ALL: [SearchCommand; 30] = [
        SearchCommand::ToggleCase,
        SearchCommand::ToggleRegex,
        SearchCommand::Refresh,
        SearchCommand::FocusEditor,
        SearchCommand::FocusResults,
        SearchCommand::Up,
        SearchCommand::Down,
        SearchCommand::PageUp,
        SearchCommand::PageDown,
        SearchCommand::First,
        SearchCommand::Last,
        SearchCommand::Open,
        SearchCommand::NextResult,
        SearchCommand::PreviousResult,
        SearchCommand::ToggleDetails,
        SearchCommand::NextInput,
        SearchCommand::PreviousInput,
        SearchCommand::ToggleWholeWord,
        SearchCommand::ToggleIgnored,
        SearchCommand::Collapse,
        SearchCommand::Expand,
        SearchCommand::CollapseAll,
        SearchCommand::ExpandAll,
        SearchCommand::Dismiss,
        SearchCommand::ToggleReplace,
        SearchCommand::ReplaceInFiles,
        SearchCommand::ReplaceOne,
        SearchCommand::ReplaceAll,
        SearchCommand::HistoryOlder,
        SearchCommand::HistoryNewer,
    ];
}

/// The Problems list in the bottom panel (M9), and stepping through problems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProblemsCommand {
    /// The list's selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter: open the selected problem (a file row: its first) and focus the editor.
    Open,
    /// Esc: back to the editor; the panel stays.
    FocusEditor,
    /// F8 / Shift+F8 from anywhere: the next / previous problem after the cursor, on through the
    /// files with problems (VS Code's "in files").
    Next,
    Previous,
}

impl ProblemsCommand {
    pub const ALL: [ProblemsCommand; 10] = [
        ProblemsCommand::Up,
        ProblemsCommand::Down,
        ProblemsCommand::PageUp,
        ProblemsCommand::PageDown,
        ProblemsCommand::First,
        ProblemsCommand::Last,
        ProblemsCommand::Open,
        ProblemsCommand::FocusEditor,
        ProblemsCommand::Next,
        ProblemsCommand::Previous,
    ];
}

/// The Locations list in the bottom panel (definitions; 9g's references).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocationsCommand {
    /// The list's selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter: open the selected place (a file row: its first) and focus the editor.
    Open,
    /// Esc: back to the editor; the panel stays.
    FocusEditor,
}

impl LocationsCommand {
    pub const ALL: [LocationsCommand; 8] = [
        LocationsCommand::Up,
        LocationsCommand::Down,
        LocationsCommand::PageUp,
        LocationsCommand::PageDown,
        LocationsCommand::First,
        LocationsCommand::Last,
        LocationsCommand::Open,
        LocationsCommand::FocusEditor,
    ];
}

/// The Source Control view's list (`Context::Scm`, while it has the keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScmCommand {
    /// The selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Left: collapse a section (from a file: select its section's header); Right: expand it.
    Collapse,
    Expand,
    /// Enter: open the selected file's diff and focus it (a header: collapse / expand).
    Open,
    /// Space: open the diff, keeping the keys in the list.
    Preview,
    /// Esc: back to the editor.
    FocusEditor,
}

impl ScmCommand {
    pub const ALL: [ScmCommand; 11] = [
        ScmCommand::Up,
        ScmCommand::Down,
        ScmCommand::PageUp,
        ScmCommand::PageDown,
        ScmCommand::First,
        ScmCommand::Last,
        ScmCommand::Collapse,
        ScmCommand::Expand,
        ScmCommand::Open,
        ScmCommand::Preview,
        ScmCommand::FocusEditor,
    ];
}

/// The spell checker's commands. The word is the spelling mark under the caret (each
/// selection's, for the add / ignore ones), else the word at the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpellCommand {
    /// The caret to the next misspelling, wrapping.
    Next,
    /// The caret to the previous misspelling, wrapping.
    Previous,
    /// Add the word to `<config dir>/dictionary.txt`.
    AddToUser,
    /// Add the word to `<workspace>/.jed/dictionary.txt`.
    AddToWorkspace,
    /// Accept the word in this buffer until it closes.
    Ignore,
    /// Turn the spell checker off / on for this buffer.
    Toggle,
    /// Open the user dictionary file (created empty when missing).
    OpenUserDictionary,
}

impl SpellCommand {
    pub const ALL: [SpellCommand; 7] = [
        SpellCommand::Next,
        SpellCommand::Previous,
        SpellCommand::AddToUser,
        SpellCommand::AddToWorkspace,
        SpellCommand::Ignore,
        SpellCommand::Toggle,
        SpellCommand::OpenUserDictionary,
    ];
}

/// The merge conflict commands: accept a side of the conflicts the selections touch, or of every
/// conflict in the file (`AcceptAll*`); move the cursor between conflicts (Alt+F8 /
/// Shift+Alt+F8); compare one against its incoming block (a read-only diff tab).
#[allow(clippy::enum_variant_names)] // the palette's names, VS Code's: they all accept
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeCommand {
    /// Keep the current side of each touched conflict (`<<<<<<<` … `=======`).
    AcceptCurrent,
    /// Keep the incoming side (VS Code's "Accept Incoming Change").
    AcceptIncoming,
    /// Keep both, current then incoming.
    AcceptBoth,
    /// Keep the base block (a `|||||||` diff3 conflict); a two-way conflict is removed.
    AcceptNone,
    /// The same for every conflict in the file.
    AcceptAllCurrent,
    AcceptAllIncoming,
    AcceptAllBoth,
    /// The cursor to the next conflict's `<<<<<<<` line, wrapping (Alt+F8).
    Next,
    /// The cursor to the previous conflict's, wrapping (Shift+Alt+F8).
    Previous,
    /// A read-only diff tab of the conflict's current and incoming blocks.
    Compare,
}

impl MergeCommand {
    pub const ALL: [MergeCommand; 10] = [
        MergeCommand::AcceptCurrent,
        MergeCommand::AcceptIncoming,
        MergeCommand::AcceptBoth,
        MergeCommand::AcceptNone,
        MergeCommand::AcceptAllCurrent,
        MergeCommand::AcceptAllIncoming,
        MergeCommand::AcceptAllBoth,
        MergeCommand::Next,
        MergeCommand::Previous,
        MergeCommand::Compare,
    ];
}

/// The Explorer view's "Git History" section (`Context::GitHistory`, while it has the keys):
/// moving the selection through the loaded commits, back to the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GitHistoryCommand {
    /// The selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter (or a click): the selected commit's tab (reusing one already showing it).
    Open,
    /// Left / Esc: back to the tree (`focused = false`); the side panel keeps the keys.
    FocusTree,
}

impl GitHistoryCommand {
    pub const ALL: [GitHistoryCommand; 8] = [
        GitHistoryCommand::Up,
        GitHistoryCommand::Down,
        GitHistoryCommand::PageUp,
        GitHistoryCommand::PageDown,
        GitHistoryCommand::First,
        GitHistoryCommand::Last,
        GitHistoryCommand::Open,
        GitHistoryCommand::FocusTree,
    ];
}

/// The Explorer view's "File History" section (`Context::FileHistory`, while it has the keys):
/// moving the selection through the active file's entries, comparing or restoring one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileHistoryCommand {
    /// The selection: a row up / down, a page, the first / last row.
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
    /// Enter (or a click): Compare, the entry against the buffer in a diff tab.
    Open,
    /// "File History: Restore Entry" (Alt+Enter): the selected entry replaces the buffer's text.
    Restore,
    /// Space: "File History: Open Entry", the entry's text in a read-only tab.
    OpenVersion,
    /// Left / Esc: back to the tree; the side panel keeps the keys.
    FocusTree,
}

impl FileHistoryCommand {
    pub const ALL: [FileHistoryCommand; 10] = [
        FileHistoryCommand::Up,
        FileHistoryCommand::Down,
        FileHistoryCommand::PageUp,
        FileHistoryCommand::PageDown,
        FileHistoryCommand::First,
        FileHistoryCommand::Last,
        FileHistoryCommand::Open,
        FileHistoryCommand::Restore,
        FileHistoryCommand::OpenVersion,
        FileHistoryCommand::FocusTree,
    ];
}

/// A commit tab's keys (`Context::Commit`, which falls back to the editor's movement, copy and
/// select keys): opening the file's diff at the cursor's stat row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitCommand {
    /// Enter: the diff of the file whose stat line the cursor is on, in the group to the right
    /// (splitting one when there is none). Not on a stat line: a message.
    Open,
    /// Alt+Enter: the whole file at the commit, as a read-only version tab.
    OpenFile,
}

impl CommitCommand {
    pub const ALL: [CommitCommand; 2] = [CommitCommand::Open, CommitCommand::OpenFile];
}

/// The completion list (`Context::Suggest`, while it's shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuggestCommand {
    /// Up / Down: the previous / next item, wrapping round.
    Up,
    Down,
    PageUp,
    PageDown,
    /// Enter / Tab: insert the selected item at every cursor.
    Accept,
    /// Esc: close the list.
    Close,
}

impl SuggestCommand {
    pub const ALL: [SuggestCommand; 6] = [
        SuggestCommand::Up,
        SuggestCommand::Down,
        SuggestCommand::PageUp,
        SuggestCommand::PageDown,
        SuggestCommand::Accept,
        SuggestCommand::Close,
    ];
}

/// The signature help popup (`Context::ParameterHints`, while it's shown with several overloads).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignatureCommand {
    /// Up / Down: the previous / next overload, wrapping round.
    Previous,
    Next,
    /// Esc: close the popup.
    Close,
}

impl SignatureCommand {
    pub const ALL: [SignatureCommand; 3] = [
        SignatureCommand::Previous,
        SignatureCommand::Next,
        SignatureCommand::Close,
    ];
}

/// The code action list (`Context::CodeActions`, while it's shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeActionCommand {
    /// Up / Down: the previous / next action, wrapping round.
    Up,
    Down,
    /// Enter: apply the selected action (a disabled one says why not).
    Accept,
    /// Esc: close the list.
    Close,
}

impl CodeActionCommand {
    pub const ALL: [CodeActionCommand; 4] = [
        CodeActionCommand::Up,
        CodeActionCommand::Down,
        CodeActionCommand::Accept,
        CodeActionCommand::Close,
    ];
}

/// An open context menu's keys (`Context::ContextMenu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextMenuCommand {
    /// Up / Down: the previous / next enabled item, wrapping round.
    Up,
    Down,
    /// Enter: close the menu and run the selected item's command.
    Accept,
    /// Esc: close the menu.
    Close,
}

impl ContextMenuCommand {
    pub const ALL: [ContextMenuCommand; 4] = [
        ContextMenuCommand::Up,
        ContextMenuCommand::Down,
        ContextMenuCommand::Accept,
        ContextMenuCommand::Close,
    ];
}

impl Command {
    /// Every command, in a stable order: what the palette lists and keybindings can name.
    pub fn all() -> Vec<Command> {
        let mut all = Vec::new();
        for motion in Motion::ALL {
            for select in [false, true] {
                all.push(Command::Move { motion, select });
            }
        }
        all.extend([
            Command::DeleteLeft,
            Command::DeleteRight,
            Command::DeleteWordLeft,
            Command::DeleteWordRight,
            Command::DeleteToLineStart,
            Command::InsertNewline,
            Command::InsertTab,
            Command::SelectAll,
            Command::CancelSelection,
            Command::AddNextMatch,
            Command::SelectAllMatches,
            Command::SkipToNextMatch,
            Command::CursorUndo,
            Command::AddCursorAbove,
            Command::AddCursorBelow,
            Command::CursorsAtLineEnds,
        ]);
        all.extend(ColumnMotion::ALL.map(Command::ColumnSelect));
        all.extend([
            Command::MoveLinesUp,
            Command::MoveLinesDown,
            Command::CopyLinesUp,
            Command::CopyLinesDown,
            Command::CommentLine,
            Command::DeleteLine,
            Command::SelectLine,
            Command::JoinLines,
            Command::InsertLineBelow,
            Command::InsertLineAbove,
            Command::IndentLines,
            Command::OutdentLines,
            Command::Undo,
            Command::Redo,
            Command::Copy,
            Command::Cut,
            Command::Paste,
            Command::Save,
            Command::SaveAs,
            Command::SaveAll,
            Command::CopyPath,
            Command::CopyRelativePath,
            Command::RevealInFinder,
            Command::Quit,
            Command::NewWindow,
            Command::CloseWindow,
            Command::CloseTab,
            Command::CloseOtherTabs,
            Command::CloseAllTabs,
            Command::CloseSavedTabs,
            Command::ReopenClosedTab,
            Command::NextTab,
            Command::PrevTab,
            Command::ToggleSidebar,
            Command::FocusExplorer,
        ]);
        all.extend((1..=PALETTE_GROUPS).map(Command::FocusGroup));
        all.extend((1..=9).map(Command::OpenTab));
        all.extend((1..=TERMINAL_GROUPS).map(Command::FocusTerminal));
        all.extend([
            Command::FocusNextGroup,
            Command::FocusPreviousGroup,
            Command::SplitRight,
            Command::SplitDown,
            Command::MoveTabToNextGroup,
            Command::MoveTabToPreviousGroup,
            Command::MoveTabLeft,
            Command::MoveTabRight,
        ]);
        all.extend(ExplorerCommand::ALL.map(Command::Explorer));
        all.extend([
            Command::ShowCommands,
            Command::CheatSheet,
            Command::QuickOpen,
            Command::GoToLine,
            Command::GoToSymbol,
            Command::GoToWorkspaceSymbol,
            Command::ManageWorkspaceTrust,
            Command::OpenLogFile,
            Command::SetLogLevel,
            Command::About,
            Command::OpenUserSettings,
            Command::OpenWorkspaceSettings,
            Command::KeyboardShortcuts,
        ]);
        all.extend(PaletteCommand::ALL.map(Command::Palette));
        all.extend([Command::OpenFind, Command::OpenReplace]);
        all.extend(FindCommand::ALL.map(Command::Find));
        all.push(Command::FindInFiles);
        all.extend(SearchCommand::ALL.map(Command::Search));
        all.extend([Command::TogglePanel, Command::ToggleProblems]);
        all.extend(ProblemsCommand::ALL.map(Command::Problems));
        all.extend([Command::ShowHover, Command::RevealDefinition]);
        all.extend(LocationsCommand::ALL.map(Command::Locations));
        all.push(Command::TriggerSuggest);
        all.extend(SuggestCommand::ALL.map(Command::Suggest));
        all.push(Command::TriggerParameterHints);
        all.extend(SignatureCommand::ALL.map(Command::Signature));
        all.push(Command::QuickFix);
        all.extend(CodeActionCommand::ALL.map(Command::CodeActions));
        all.extend(ContextMenuCommand::ALL.map(Command::ContextMenu));
        all.extend([Command::GoToReferences, Command::RenameSymbol, Command::FormatDocument]);
        all.push(Command::SwitchHeaderSource);
        all.extend([Command::ReloadFromDisk, Command::KeepMine]);
        all.extend([
            Command::StageHunk,
            Command::UnstageHunk,
            Command::RevertHunk,
            Command::StageSelectedRanges,
            Command::UnstageSelectedRanges,
            Command::RevertSelectedRanges,
            Command::NextChange,
            Command::PreviousChange,
            Command::CompareWithSaved,
            Command::CompareActiveFileWith,
            Command::CompareOpenEditors,
            Command::ApplyChangeToRight,
            Command::ApplyChangeToLeft,
            Command::OpenChange,
            Command::ToggleChanges,
            Command::StageFile,
            Command::UnstageFile,
            Command::StageAll,
            Command::DiscardChanges,
            Command::DiscardAll,
            Command::ResolveOurs,
            Command::ResolveTheirs,
            Command::UnstageAll,
            Command::ScmRefresh,
            Command::FocusScm,
        ]);
        all.extend(ScmCommand::ALL.map(Command::Scm));
        all.extend(MergeCommand::ALL.map(Command::Merge));
        all.extend(SpellCommand::ALL.map(Command::Spell));
        all.extend(GitHistoryCommand::ALL.map(Command::GitHistory));
        all.extend(FileHistoryCommand::ALL.map(Command::FileHistory));
        all.extend(CommitCommand::ALL.map(Command::Commit));
        all.extend([
            Command::ShowFileHistory,
            Command::RestoreFileHistory,
            Command::CompareFileHistory,
            Command::OpenFileHistory,
            Command::RestoreFileHistorySelection,
            Command::OpenFileAtCommit,
        ]);
        all.extend([
            Command::RunTask,
            Command::SelectEnvironment,
            Command::NewShell,
            Command::ClaudeNewSession,
            Command::MoveTerminalToEditor,
            Command::MoveTerminalToArea,
            Command::InstallShellIntegration,
            Command::KillTask,
            Command::CloseTask,
        ]);
        all.extend(TaskCommand::ALL.map(Command::Task));
        all.extend(ShellCommand::ALL.map(Command::Shell));
        all.extend(TermSearchCommand::ALL.map(Command::TermSearch));
        all.push(Command::OpenRecentWorkspace);
        all.push(Command::ToggleRenderWhitespace);
        all.push(Command::ToggleWordWrap);
        all.extend([
            Command::IndentUsingSpaces,
            Command::IndentUsingTabs,
            Command::ChangeTabDisplaySize,
            Command::DetectIndentation,
            Command::ConvertIndentationToSpaces,
            Command::ConvertIndentationToTabs,
        ]);
        all.extend([Command::ReopenAsHex, Command::ReopenAsText, Command::ReopenAsImage]);
        all.extend([
            Command::ImageZoomIn,
            Command::ImageZoomOut,
            Command::ImageZoomFit,
            Command::ImageActualSize,
        ]);
        all.extend([
            Command::HexToggleInspector,
            Command::HexToggleByteOrder,
            Command::HexCycleGrouping,
            Command::HexCopyValue,
            Command::HexFollowPointer,
            Command::HexCopyAs,
        ]);
        all.push(Command::OpenMarkdownPreview);
        all.extend([Command::NewUntitledFile, Command::ChangeLanguageMode]);
        all.push(Command::ToggleBlame);
        all.extend([Command::NavBack, Command::NavForward]);
        all.extend([
            Command::OpenToolLog,
            Command::ClearToolLog,
            Command::ShowTools,
            Command::ToggleToolTrace,
            Command::RestartServer,
            Command::RebuildSyntaxPlugins,
        ]);
        all.extend(ToolsCommand::ALL.map(Command::Tools));
        all.extend([
            Command::ShowReview,
            Command::ReviewRefresh,
            Command::ReviewSwitch,
            Command::ReviewNextThread,
            Command::ReviewPrevThread,
            Command::ReviewComment,
            Command::ReviewSaveComment,
            Command::ReviewCancelComment,
            Command::ReviewCommentNow,
            Command::ReviewEditDraft,
            Command::ReviewDeleteDraft,
            Command::ReviewSubmitComment,
            Command::ReviewSubmitApprove,
            Command::ReviewSubmitRequestChanges,
            Command::ReviewReply,
            Command::ReviewResolve,
            Command::ReviewToggleFiles,
            Command::ReviewEditComment,
            Command::ReviewDeleteComment,
            Command::ReviewApplySuggestion,
            Command::ReviewInsertSuggestion,
            Command::ReviewOpenThread,
            Command::ReviewOpenConversation,
            Command::ReviewOpenOnForge,
            Command::ReviewWithdraw,
            Command::ReviewDiscardPending,
            Command::ReviewCopyLink,
            Command::ReviewCommentOnMergeRequest,
        ]);
        all.extend(ReviewCommand::ALL.map(Command::Review));
        all.extend(crate::comment_format::Style::ALL.map(Command::ReviewFormat));
        all
    }

    /// The command with this stable name (as used in `keybindings.toml`).
    pub fn from_name(name: &str) -> Option<Command> {
        Command::all().into_iter().find(|c| c.name() == name)
    }

    /// Whether the palette lists it: everything except the palette's own keys.
    pub fn in_palette(&self) -> bool {
        !matches!(self, Command::Palette(_))
    }

    /// Stable name, used in logs, keybinding config and the palette.
    pub fn name(&self) -> String {
        match self {
            Command::Move { motion, select } => {
                let m = match motion {
                    Motion::Left => "left",
                    Motion::Right => "right",
                    Motion::Up => "up",
                    Motion::Down => "down",
                    Motion::WordLeft => "wordLeft",
                    Motion::WordRight => "wordRight",
                    Motion::LineStart => "home",
                    Motion::LineEnd => "end",
                    Motion::DocStart => "top",
                    Motion::DocEnd => "bottom",
                    Motion::PageUp => "pageUp",
                    Motion::PageDown => "pageDown",
                };
                format!("cursor.{m}{}", if *select { ".select" } else { "" })
            }
            Command::DeleteLeft => "edit.deleteLeft".into(),
            Command::DeleteRight => "edit.deleteRight".into(),
            Command::DeleteWordLeft => "edit.deleteWordLeft".into(),
            Command::DeleteWordRight => "edit.deleteWordRight".into(),
            Command::DeleteToLineStart => "edit.deleteToLineStart".into(),
            Command::InsertNewline => "edit.newline".into(),
            Command::InsertTab => "edit.tab".into(),
            Command::SelectAll => "selection.all".into(),
            Command::CancelSelection => "selection.cancel".into(),
            Command::AddNextMatch => "selection.addNextMatch".into(),
            Command::SelectAllMatches => "selection.selectAllMatches".into(),
            Command::SkipToNextMatch => "selection.moveToNextMatch".into(),
            Command::CursorUndo => "cursor.undo".into(),
            Command::AddCursorAbove => "selection.addCursorAbove".into(),
            Command::AddCursorBelow => "selection.addCursorBelow".into(),
            Command::CursorsAtLineEnds => "selection.addCursorsToLineEnds".into(),
            Command::ColumnSelect(m) => format!("selection.columnSelect{}", column_motion_name(*m)),
            Command::MoveLinesUp => "edit.moveLinesUp".into(),
            Command::MoveLinesDown => "edit.moveLinesDown".into(),
            Command::CopyLinesUp => "edit.copyLinesUp".into(),
            Command::CopyLinesDown => "edit.copyLinesDown".into(),
            Command::CommentLine => "edit.commentLine".into(),
            Command::DeleteLine => "editor.action.deleteLines".into(),
            Command::SelectLine => "expandLineSelection".into(),
            Command::JoinLines => "editor.action.joinLines".into(),
            Command::InsertLineBelow => "editor.action.insertLineAfter".into(),
            Command::InsertLineAbove => "editor.action.insertLineBefore".into(),
            Command::IndentLines => "edit.indentLines".into(),
            Command::OutdentLines => "edit.outdentLines".into(),
            Command::Undo => "edit.undo".into(),
            Command::Redo => "edit.redo".into(),
            Command::Copy => "edit.copy".into(),
            Command::Cut => "edit.cut".into(),
            Command::Paste => "edit.paste".into(),
            Command::Save => "file.save".into(),
            Command::SaveAs => "file.saveAs".into(),
            Command::SaveAll => "file.saveAll".into(),
            Command::CopyPath => "file.copyPath".into(),
            Command::CopyRelativePath => "file.copyRelativePath".into(),
            Command::RevealInFinder => "file.revealInFinder".into(),
            Command::Quit => "app.quit".into(),
            Command::NewWindow => "window.new".into(),
            Command::CloseWindow => "window.close".into(),
            Command::CloseTab => "tab.close".into(),
            Command::CloseOtherTabs => "tab.closeOthers".into(),
            Command::CloseAllTabs => "tab.closeAll".into(),
            Command::CloseSavedTabs => "tab.closeSaved".into(),
            Command::OpenTab(n) => format!("tab.open{n}"),
            Command::ReopenClosedTab => "tab.reopenClosed".into(),
            Command::NextTab => "tab.next".into(),
            Command::PrevTab => "tab.previous".into(),
            Command::ToggleSidebar => "view.toggleSidebar".into(),
            Command::FocusExplorer => "view.focusExplorer".into(),
            Command::FocusGroup(n) => format!("view.focusGroup{n}"),
            Command::FocusTerminal(n) => format!("view.focusTerminal{n}"),
            Command::FocusNextGroup => "view.focusNextGroup".into(),
            Command::FocusPreviousGroup => "view.focusPreviousGroup".into(),
            Command::SplitRight => "view.splitRight".into(),
            Command::SplitDown => "view.splitDown".into(),
            Command::MoveTabToNextGroup => "view.moveEditorToNextGroup".into(),
            Command::MoveTabToPreviousGroup => "view.moveEditorToPreviousGroup".into(),
            Command::MoveTabLeft => "view.moveEditorLeft".into(),
            Command::MoveTabRight => "view.moveEditorRight".into(),
            Command::Explorer(c) => format!(
                "explorer.{}",
                match c {
                    X::Up => "up",
                    X::Down => "down",
                    X::PageUp => "pageUp",
                    X::PageDown => "pageDown",
                    X::First => "first",
                    X::Last => "last",
                    X::Left => "collapse",
                    X::Right => "expand",
                    X::Open => "open",
                    X::Preview => "preview",
                    X::NewFile => "newFile",
                    X::NewFolder => "newFolder",
                    X::Rename => "rename",
                    X::Delete => "delete",
                    X::ShowHistory => "showFileHistory",
                    X::FindInFolder => "findInFolder",
                    X::CopyPath => "copyPath",
                    X::CopyRelativePath => "copyRelativePath",
                    X::RevealInFinder => "revealInFinder",
                    X::RevealActive => "revealActiveFile",
                    X::CollapseAll => "collapseFolders",
                }
            ),
            Command::ShowCommands => "palette.showCommands".into(),
            Command::CheatSheet => "help.cheatSheet".into(),
            Command::QuickOpen => "palette.quickOpen".into(),
            Command::GoToLine => "palette.goToLine".into(),
            Command::GoToSymbol => "palette.goToSymbol".into(),
            Command::GoToWorkspaceSymbol => "palette.goToWorkspaceSymbol".into(),
            Command::ManageWorkspaceTrust => "workspace.manageTrust".into(),
            Command::OpenLogFile => "log.open".into(),
            Command::SetLogLevel => "log.setLevel".into(),
            Command::About => "help.about".into(),
            Command::OpenUserSettings => "preferences.openUserSettings".into(),
            Command::OpenWorkspaceSettings => "preferences.openWorkspaceSettings".into(),
            Command::KeyboardShortcuts => "preferences.keyboardShortcuts".into(),
            Command::Palette(c) => format!(
                "palette.{}",
                match c {
                    PaletteCommand::Next => "next",
                    PaletteCommand::Previous => "previous",
                    PaletteCommand::PageDown => "pageDown",
                    PaletteCommand::PageUp => "pageUp",
                    PaletteCommand::Accept => "accept",
                    PaletteCommand::Close => "close",
                }
            ),
            Command::OpenFind => "find.open".into(),
            Command::OpenReplace => "find.openReplace".into(),
            Command::Find(c) => format!(
                "find.{}",
                match c {
                    FindCommand::Next => "next",
                    FindCommand::Previous => "previous",
                    FindCommand::ToggleCase => "toggleCase",
                    FindCommand::ToggleWholeWord => "toggleWholeWord",
                    FindCommand::ToggleRegex => "toggleRegex",
                    FindCommand::ToggleHex => "toggleHex",
                    FindCommand::SelectAllMatches => "selectAllMatches",
                    FindCommand::ReplaceOne => "replace",
                    FindCommand::ReplaceAll => "replaceAll",
                    FindCommand::SwitchField => "switchField",
                    FindCommand::Close => "close",
                    FindCommand::HistoryOlder => "historyOlder",
                    FindCommand::HistoryNewer => "historyNewer",
                }
            ),
            Command::FindInFiles => "search.findInFiles".into(),
            Command::Search(c) => format!(
                "search.{}",
                match c {
                    SearchCommand::ToggleCase => "toggleCase",
                    SearchCommand::ToggleRegex => "toggleRegex",
                    SearchCommand::Refresh => "refresh",
                    SearchCommand::FocusEditor => "focusEditor",
                    SearchCommand::FocusResults => "focusResults",
                    SearchCommand::Up => "up",
                    SearchCommand::Down => "down",
                    SearchCommand::PageUp => "pageUp",
                    SearchCommand::PageDown => "pageDown",
                    SearchCommand::First => "first",
                    SearchCommand::Last => "last",
                    SearchCommand::Open => "open",
                    SearchCommand::NextResult => "next",
                    SearchCommand::PreviousResult => "previous",
                    SearchCommand::ToggleDetails => "toggleDetails",
                    SearchCommand::NextInput => "nextInput",
                    SearchCommand::PreviousInput => "previousInput",
                    SearchCommand::ToggleWholeWord => "toggleWholeWord",
                    SearchCommand::ToggleIgnored => "toggleIgnored",
                    SearchCommand::Collapse => "collapse",
                    SearchCommand::Expand => "expand",
                    SearchCommand::CollapseAll => "collapseAll",
                    SearchCommand::ExpandAll => "expandAll",
                    SearchCommand::Dismiss => "dismiss",
                    SearchCommand::ToggleReplace => "toggleReplace",
                    SearchCommand::ReplaceInFiles => "replaceInFiles",
                    SearchCommand::ReplaceOne => "replace",
                    SearchCommand::ReplaceAll => "replaceAll",
                    SearchCommand::HistoryOlder => "historyOlder",
                    SearchCommand::HistoryNewer => "historyNewer",
                }
            ),
            Command::TogglePanel => "view.togglePanel".into(),
            Command::ToggleProblems => "view.toggleProblems".into(),
            Command::Problems(c) => format!(
                "problems.{}",
                match c {
                    ProblemsCommand::Up => "up",
                    ProblemsCommand::Down => "down",
                    ProblemsCommand::PageUp => "pageUp",
                    ProblemsCommand::PageDown => "pageDown",
                    ProblemsCommand::First => "first",
                    ProblemsCommand::Last => "last",
                    ProblemsCommand::Open => "open",
                    ProblemsCommand::FocusEditor => "focusEditor",
                    ProblemsCommand::Next => "next",
                    ProblemsCommand::Previous => "previous",
                }
            ),
            Command::ShowHover => "editor.showHover".into(),
            Command::RevealDefinition => "editor.revealDefinition".into(),
            Command::Locations(c) => format!(
                "locations.{}",
                match c {
                    LocationsCommand::Up => "up",
                    LocationsCommand::Down => "down",
                    LocationsCommand::PageUp => "pageUp",
                    LocationsCommand::PageDown => "pageDown",
                    LocationsCommand::First => "first",
                    LocationsCommand::Last => "last",
                    LocationsCommand::Open => "open",
                    LocationsCommand::FocusEditor => "focusEditor",
                }
            ),
            Command::TriggerSuggest => "editor.triggerSuggest".into(),
            Command::TriggerParameterHints => "editor.triggerParameterHints".into(),
            Command::Signature(c) => format!(
                "signature.{}",
                match c {
                    SignatureCommand::Previous => "previous",
                    SignatureCommand::Next => "next",
                    SignatureCommand::Close => "close",
                }
            ),
            Command::Suggest(c) => format!(
                "suggest.{}",
                match c {
                    SuggestCommand::Up => "up",
                    SuggestCommand::Down => "down",
                    SuggestCommand::PageUp => "pageUp",
                    SuggestCommand::PageDown => "pageDown",
                    SuggestCommand::Accept => "accept",
                    SuggestCommand::Close => "close",
                }
            ),
            Command::ContextMenu(c) => format!(
                "contextMenu.{}",
                match c {
                    ContextMenuCommand::Up => "up",
                    ContextMenuCommand::Down => "down",
                    ContextMenuCommand::Accept => "accept",
                    ContextMenuCommand::Close => "close",
                }
            ),
            Command::QuickFix => "editor.action.quickFix".into(),
            Command::CodeActions(c) => format!(
                "codeActions.{}",
                match c {
                    CodeActionCommand::Up => "up",
                    CodeActionCommand::Down => "down",
                    CodeActionCommand::Accept => "accept",
                    CodeActionCommand::Close => "close",
                }
            ),
            Command::GoToReferences => "editor.goToReferences".into(),
            Command::RenameSymbol => "editor.rename".into(),
            Command::FormatDocument => "editor.formatDocument".into(),
            Command::SwitchHeaderSource => "editor.switchHeaderSource".into(),
            Command::ReloadFromDisk => "file.reloadFromDisk".into(),
            Command::KeepMine => "file.keepMine".into(),
            Command::StageHunk => "git.stageHunk".into(),
            Command::UnstageHunk => "git.unstageHunk".into(),
            Command::RevertHunk => "git.revertHunk".into(),
            Command::StageSelectedRanges => "git.stageSelectedRanges".into(),
            Command::UnstageSelectedRanges => "git.unstageSelectedRanges".into(),
            Command::RevertSelectedRanges => "git.revertSelectedRanges".into(),
            Command::NextChange => "editor.nextChange".into(),
            Command::CompareWithSaved => "file.compareWithSaved".into(),
            Command::CompareActiveFileWith => "file.compareActiveFileWith".into(),
            Command::CompareOpenEditors => "file.compareOpenEditors".into(),
            Command::ApplyChangeToRight => "diff.applyChangeToRight".into(),
            Command::ApplyChangeToLeft => "diff.applyChangeToLeft".into(),
            Command::ShowFileHistory => "fileHistory.show".into(),
            Command::RestoreFileHistory => "fileHistory.restore".into(),
            Command::CompareFileHistory => "fileHistory.compare".into(),
            Command::OpenFileHistory => "fileHistory.openVersion".into(),
            Command::RestoreFileHistorySelection => "fileHistory.restoreSelection".into(),
            Command::OpenFileAtCommit => "git.openFileAtCommit".into(),
            Command::OpenChange => "git.openChange".into(),
            Command::ToggleChanges => "git.toggleChanges".into(),
            Command::StageFile => "git.stageFile".into(),
            Command::UnstageFile => "git.unstageFile".into(),
            Command::StageAll => "git.stageAll".into(),
            Command::DiscardChanges => "git.clean".into(),
            Command::DiscardAll => "git.cleanAll".into(),
            Command::ResolveOurs => "git.resolveOurs".into(),
            Command::ResolveTheirs => "git.resolveTheirs".into(),
            Command::UnstageAll => "git.unstageAll".into(),
            Command::ScmRefresh => "git.refresh".into(),
            Command::FocusScm => "view.focusSourceControl".into(),
            Command::Scm(c) => format!(
                "scm.{}",
                match c {
                    ScmCommand::Up => "up",
                    ScmCommand::Down => "down",
                    ScmCommand::PageUp => "pageUp",
                    ScmCommand::PageDown => "pageDown",
                    ScmCommand::First => "first",
                    ScmCommand::Last => "last",
                    ScmCommand::Collapse => "collapse",
                    ScmCommand::Expand => "expand",
                    ScmCommand::Open => "open",
                    ScmCommand::Preview => "preview",
                    ScmCommand::FocusEditor => "focusEditor",
                }
            ),
            Command::Merge(c) => format!(
                "merge.{}",
                match c {
                    MergeCommand::AcceptCurrent => "acceptCurrent",
                    MergeCommand::AcceptIncoming => "acceptIncoming",
                    MergeCommand::AcceptBoth => "acceptBoth",
                    MergeCommand::AcceptNone => "acceptNone",
                    MergeCommand::AcceptAllCurrent => "acceptAllCurrent",
                    MergeCommand::AcceptAllIncoming => "acceptAllIncoming",
                    MergeCommand::AcceptAllBoth => "acceptAllBoth",
                    MergeCommand::Next => "nextConflict",
                    MergeCommand::Previous => "previousConflict",
                    MergeCommand::Compare => "compareCurrent",
                }
            ),
            Command::Spell(c) => format!(
                "spell.{}",
                match c {
                    SpellCommand::Next => "next",
                    SpellCommand::Previous => "previous",
                    SpellCommand::AddToUser => "addToUser",
                    SpellCommand::AddToWorkspace => "addToWorkspace",
                    SpellCommand::Ignore => "ignore",
                    SpellCommand::Toggle => "toggle",
                    SpellCommand::OpenUserDictionary => "openUserDictionary",
                }
            ),
            Command::GitHistory(c) => format!(
                "gitHistory.{}",
                match c {
                    GitHistoryCommand::Up => "up",
                    GitHistoryCommand::Down => "down",
                    GitHistoryCommand::PageUp => "pageUp",
                    GitHistoryCommand::PageDown => "pageDown",
                    GitHistoryCommand::First => "first",
                    GitHistoryCommand::Last => "last",
                    GitHistoryCommand::Open => "open",
                    GitHistoryCommand::FocusTree => "focusTree",
                }
            ),
            Command::FileHistory(c) => format!(
                "fileHistory.{}",
                match c {
                    FileHistoryCommand::Up => "up",
                    FileHistoryCommand::Down => "down",
                    FileHistoryCommand::PageUp => "pageUp",
                    FileHistoryCommand::PageDown => "pageDown",
                    FileHistoryCommand::First => "first",
                    FileHistoryCommand::Last => "last",
                    FileHistoryCommand::Open => "open",
                    FileHistoryCommand::Restore => "restoreEntry",
                    FileHistoryCommand::OpenVersion => "openEntry",
                    FileHistoryCommand::FocusTree => "focusTree",
                }
            ),
            Command::Commit(c) => format!(
                "commit.{}",
                match c {
                    CommitCommand::Open => "open",
                    CommitCommand::OpenFile => "openFile",
                }
            ),
            Command::PreviousChange => "editor.previousChange".into(),
            Command::RunTask => "task.run".into(),
            Command::SelectEnvironment => "task.selectEnvironment".into(),
            Command::NewShell => "terminal.newShell".into(),
            Command::ClaudeNewSession => "claude.newSession".into(),
            Command::MoveTerminalToEditor => "terminal.moveToEditor".into(),
            Command::MoveTerminalToArea => "terminal.moveToTerminal".into(),
            Command::InstallShellIntegration => "terminal.installShellIntegration".into(),
            Command::KillTask => "task.kill".into(),
            Command::CloseTask => "task.close".into(),
            Command::OpenRecentWorkspace => "workspace.openRecent".into(),
            Command::ToggleRenderWhitespace => "view.toggleRenderWhitespace".into(),
            Command::ToggleWordWrap => "view.toggleWordWrap".into(),
            Command::IndentUsingSpaces => "editor.indentUsingSpaces".into(),
            Command::IndentUsingTabs => "editor.indentUsingTabs".into(),
            Command::ChangeTabDisplaySize => "editor.changeTabDisplaySize".into(),
            Command::DetectIndentation => "editor.detectIndentation".into(),
            Command::ConvertIndentationToSpaces => "editor.indentationToSpaces".into(),
            Command::ConvertIndentationToTabs => "editor.indentationToTabs".into(),
            Command::ReopenAsHex => "view.reopenAsHex".into(),
            Command::OpenMarkdownPreview => "markdown.openPreview".into(),
            Command::ReopenAsText => "view.reopenAsText".into(),
            Command::ReopenAsImage => "view.reopenAsImage".into(),
            Command::ImageZoomIn => "image.zoomIn".into(),
            Command::ImageZoomOut => "image.zoomOut".into(),
            Command::ImageZoomFit => "image.zoomFit".into(),
            Command::ImageActualSize => "image.actualSize".into(),
            Command::HexToggleInspector => "hex.toggleInspector".into(),
            Command::HexToggleByteOrder => "hex.toggleEndianness".into(),
            Command::HexCycleGrouping => "hex.cycleGrouping".into(),
            Command::HexFollowPointer => "hex.followPointer".into(),
            Command::HexCopyAs => "hex.copyAs".into(),
            Command::HexCopyValue => "hex.copyValue".into(),
            Command::NewUntitledFile => "file.newUntitled".into(),
            Command::ChangeLanguageMode => "editor.changeLanguageMode".into(),
            Command::ToggleBlame => "git.toggleBlame".into(),
            Command::NavBack => "nav.back".into(),
            Command::NavForward => "nav.forward".into(),
            Command::OpenToolLog => "tools.openLog".into(),
            Command::ClearToolLog => "tools.clearLog".into(),
            Command::ShowTools => "tools.show".into(),
            Command::ShowReview => "review.show".into(),
            Command::ReviewRefresh => "review.refresh".into(),
            Command::ReviewSwitch => "review.switch".into(),
            Command::ReviewNextThread => "review.nextThread".into(),
            Command::ReviewPrevThread => "review.previousThread".into(),
            Command::ReviewComment => "review.comment".into(),
            Command::ReviewSaveComment => "review.saveComment".into(),
            Command::ReviewCancelComment => "review.cancelComment".into(),
            Command::ReviewCommentNow => "review.commentNow".into(),
            Command::ReviewEditDraft => "review.editDraft".into(),
            Command::ReviewDeleteDraft => "review.deleteDraft".into(),
            Command::ReviewSubmitComment => "review.submitComment".into(),
            Command::ReviewSubmitApprove => "review.submitApprove".into(),
            Command::ReviewSubmitRequestChanges => "review.submitRequestChanges".into(),
            Command::ReviewReply => "review.reply".into(),
            Command::ReviewResolve => "review.resolve".into(),
            Command::ReviewToggleFiles => "review.toggleFiles".into(),
            Command::ReviewEditComment => "review.editComment".into(),
            Command::ReviewDeleteComment => "review.deleteComment".into(),
            Command::ReviewApplySuggestion => "review.applySuggestion".into(),
            Command::ReviewInsertSuggestion => "review.insertSuggestion".into(),
            Command::ReviewOpenThread => "review.openThread".into(),
            Command::ReviewOpenConversation => "review.openConversation".into(),
            Command::ReviewFormat(s) => format!("review.format.{}", s.name()),
            Command::ReviewOpenOnForge => "review.openOnForge".into(),
            Command::ReviewWithdraw => "review.withdraw".into(),
            Command::ReviewDiscardPending => "review.discardPending".into(),
            Command::ReviewCopyLink => "review.copyLink".into(),
            Command::ReviewCommentOnMergeRequest => "review.commentOnMergeRequest".into(),
            Command::Review(c) => format!(
                "reviewView.{}",
                match c {
                    ReviewCommand::Up => "up",
                    ReviewCommand::Down => "down",
                    ReviewCommand::PageUp => "pageUp",
                    ReviewCommand::PageDown => "pageDown",
                    ReviewCommand::First => "first",
                    ReviewCommand::Last => "last",
                    ReviewCommand::Open => "open",
                    ReviewCommand::ToggleViewed => "toggleViewed",
                    ReviewCommand::FocusEditor => "focusEditor",
                    ReviewCommand::Delete => "delete",
                }
            ),
            Command::ToggleToolTrace => "tools.toggleTrace".into(),
            Command::RestartServer => "tools.restartServer".into(),
            Command::RebuildSyntaxPlugins => "languages.rebuildSyntaxPlugins".into(),
            Command::Tools(c) => format!(
                "toolsView.{}",
                match c {
                    ToolsCommand::Up => "up",
                    ToolsCommand::Down => "down",
                    ToolsCommand::PageUp => "pageUp",
                    ToolsCommand::PageDown => "pageDown",
                    ToolsCommand::First => "first",
                    ToolsCommand::Last => "last",
                    ToolsCommand::Open => "open",
                    ToolsCommand::FocusEditor => "focusEditor",
                }
            ),
            Command::Task(c) => format!(
                "task.{}",
                match c {
                    TaskCommand::ScrollUp => "scrollUp",
                    TaskCommand::ScrollDown => "scrollDown",
                    TaskCommand::PageUp => "scrollPageUp",
                    TaskCommand::PageDown => "scrollPageDown",
                    TaskCommand::Top => "scrollToTop",
                    TaskCommand::Bottom => "scrollToBottom",
                    TaskCommand::Clear => "clear",
                    TaskCommand::FocusEditor => "focusEditor",
                }
            ),
            Command::Shell(c) => format!(
                "terminal.{}",
                match c {
                    ShellCommand::ScrollUp => "scrollUp",
                    ShellCommand::ScrollDown => "scrollDown",
                    ShellCommand::PageUp => "scrollPageUp",
                    ShellCommand::PageDown => "scrollPageDown",
                    ShellCommand::Top => "scrollToTop",
                    ShellCommand::Bottom => "scrollToBottom",
                    ShellCommand::Clear => "clear",
                }
            ),
            Command::TermSearch(c) => format!(
                "terminal.search.{}",
                match c {
                    TermSearchCommand::Open => "open",
                    TermSearchCommand::Next => "next",
                    TermSearchCommand::Previous => "previous",
                    TermSearchCommand::ToggleCase => "toggleCase",
                    TermSearchCommand::Close => "close",
                }
            ),
        }
    }

    /// What the palette shows, "Category: Action" as VS Code does.
    pub fn title(&self) -> String {
        let s = match self {
            Command::Move { motion, select } => {
                let m = match motion {
                    Motion::Left => "Left",
                    Motion::Right => "Right",
                    Motion::Up => "Up",
                    Motion::Down => "Down",
                    Motion::WordLeft => "Word Left",
                    Motion::WordRight => "Word Right",
                    Motion::LineStart => "Line Start",
                    Motion::LineEnd => "Line End",
                    Motion::DocStart => "File Start",
                    Motion::DocEnd => "File End",
                    Motion::PageUp => "Page Up",
                    Motion::PageDown => "Page Down",
                };
                let verb = if *select { "Select" } else { "Move" };
                let to = matches!(
                    motion,
                    Motion::LineStart | Motion::LineEnd | Motion::DocStart | Motion::DocEnd
                );
                return format!("Cursor: {verb} {}{m}", if to { "to " } else { "" });
            }
            Command::DeleteLeft => "Edit: Delete Left",
            Command::DeleteRight => "Edit: Delete Right",
            Command::DeleteWordLeft => "Edit: Delete Word Left",
            Command::DeleteWordRight => "Edit: Delete Word Right",
            Command::DeleteToLineStart => "Edit: Delete to Line Start",
            Command::InsertNewline => "Edit: Insert Line Break",
            Command::InsertTab => "Edit: Insert Tab",
            Command::SelectAll => "Selection: Select All",
            Command::CancelSelection => "Selection: Cancel Selection",
            Command::AddNextMatch => "Selection: Add Selection to Next Find Match",
            Command::SelectAllMatches => "Selection: Select All Occurrences of Find Match",
            Command::SkipToNextMatch => "Selection: Move Last Selection to Next Find Match",
            Command::CursorUndo => "Cursor: Cursor Undo",
            Command::AddCursorAbove => "Selection: Add Cursor Above",
            Command::AddCursorBelow => "Selection: Add Cursor Below",
            Command::CursorsAtLineEnds => "Selection: Add Cursors to Line Ends",
            Command::ColumnSelect(m) => {
                let m = match m {
                    ColumnMotion::PageUp => "Page Up",
                    ColumnMotion::PageDown => "Page Down",
                    m => column_motion_name(*m),
                };
                return format!("Selection: Column Select {m}");
            }
            Command::MoveLinesUp => "Edit: Move Line Up",
            Command::MoveLinesDown => "Edit: Move Line Down",
            Command::CopyLinesUp => "Edit: Copy Line Up",
            Command::CopyLinesDown => "Edit: Copy Line Down",
            Command::CommentLine => "Edit: Toggle Line Comment",
            Command::DeleteLine => "Edit: Delete Line",
            Command::SelectLine => "Selection: Select Line",
            Command::JoinLines => "Edit: Join Lines",
            Command::InsertLineBelow => "Edit: Insert Line Below",
            Command::InsertLineAbove => "Edit: Insert Line Above",
            Command::IndentLines => "Edit: Indent Line",
            Command::OutdentLines => "Edit: Outdent Line",
            Command::Undo => "Edit: Undo",
            Command::Redo => "Edit: Redo",
            Command::Copy => "Edit: Copy",
            Command::Cut => "Edit: Cut",
            Command::Paste => "Edit: Paste",
            Command::Save => "File: Save",
            Command::SaveAs => "File: Save As…",
            Command::SaveAll => "File: Save All",
            Command::CopyPath => "File: Copy Path of Active File",
            Command::CopyRelativePath => "File: Copy Relative Path of Active File",
            Command::RevealInFinder => "File: Reveal in Finder",
            Command::Quit => "File: Quit",
            Command::NewWindow => "Window: New Window",
            Command::CloseWindow => "Window: Close Window",
            Command::CloseTab => "View: Close Editor",
            Command::CloseOtherTabs => "View: Close Other Editors in Group",
            Command::CloseAllTabs => "View: Close All Editors in Group",
            Command::CloseSavedTabs => "View: Close Saved Editors in Group",
            Command::OpenTab(9) => "View: Open Last Editor in Group",
            Command::OpenTab(n) => return format!("View: Open Editor at Index {n}"),
            Command::ReopenClosedTab => "View: Reopen Closed Editor",
            Command::NextTab => "View: Open Next Editor",
            Command::PrevTab => "View: Open Previous Editor",
            Command::ToggleSidebar => "View: Toggle Side Bar Visibility",
            Command::FocusExplorer => "View: Show Explorer",
            Command::FocusGroup(n) => return format!("View: Focus Editor Group {n}"),
            Command::ReviewFormat(s) => return format!("Code Review: {}", s.title()),
            Command::FocusTerminal(n) => return format!("View: Focus Terminal Area {n}"),
            Command::FocusNextGroup => "View: Focus Next Editor Group",
            Command::FocusPreviousGroup => "View: Focus Previous Editor Group",
            Command::SplitRight => "View: Split Editor Right",
            Command::SplitDown => "View: Split Editor Down",
            Command::MoveTabToNextGroup => "View: Move Editor into Next Group",
            Command::MoveTabToPreviousGroup => "View: Move Editor into Previous Group",
            Command::MoveTabLeft => "View: Move Editor Left",
            Command::MoveTabRight => "View: Move Editor Right",
            Command::Explorer(c) => match c {
                X::Up => "Explorer: Select Previous",
                X::Down => "Explorer: Select Next",
                X::PageUp => "Explorer: Page Up",
                X::PageDown => "Explorer: Page Down",
                X::First => "Explorer: Select First",
                X::Last => "Explorer: Select Last",
                X::Left => "Explorer: Collapse",
                X::Right => "Explorer: Expand",
                X::Open => "Explorer: Open",
                X::Preview => "Explorer: Open, Keep Focus",
                X::NewFile => "Explorer: New File",
                X::NewFolder => "Explorer: New Folder",
                X::Rename => "Explorer: Rename",
                X::Delete => "Explorer: Delete",
                X::ShowHistory => "Explorer: Show File History",
                X::FindInFolder => "Explorer: Find in Folder…",
                X::CopyPath => "Explorer: Copy Path",
                X::CopyRelativePath => "Explorer: Copy Relative Path",
                X::RevealInFinder => "Explorer: Reveal in Finder",
                X::RevealActive => "Explorer: Reveal Active File",
                X::CollapseAll => "Explorer: Collapse Folders",
            },
            Command::ShowCommands => "Show All Commands",
            Command::CheatSheet => "Help: Keyboard Cheat Sheet",
            Command::QuickOpen => "Go to File…",
            Command::GoToLine => "Go to Line…",
            Command::GoToSymbol => "Go to Symbol in Editor…",
            Command::GoToWorkspaceSymbol => "Go to Symbol in Workspace…",
            Command::ManageWorkspaceTrust => "Workspaces: Manage Workspace Trust",
            Command::OpenLogFile => "Developer: Open Log File",
            Command::SetLogLevel => "Developer: Set Log Level…",
            Command::About => "Help: About",
            Command::OpenUserSettings => "Preferences: Open User Settings",
            Command::OpenWorkspaceSettings => "Preferences: Open Workspace Settings",
            Command::KeyboardShortcuts => "Preferences: Keyboard Shortcuts",
            Command::Palette(c) => match c {
                PaletteCommand::Next => "Palette: Select Next",
                PaletteCommand::Previous => "Palette: Select Previous",
                PaletteCommand::PageDown => "Palette: Page Down",
                PaletteCommand::PageUp => "Palette: Page Up",
                PaletteCommand::Accept => "Palette: Accept",
                PaletteCommand::Close => "Palette: Close",
            },
            Command::OpenFind => "Find: Find",
            Command::OpenReplace => "Find: Replace",
            Command::Find(c) => match c {
                FindCommand::Next => "Find: Find Next",
                FindCommand::Previous => "Find: Find Previous",
                FindCommand::ToggleCase => "Find: Toggle Match Case",
                FindCommand::ToggleWholeWord => "Find: Toggle Match Whole Word",
                FindCommand::ToggleRegex => "Find: Toggle Use Regular Expression",
                FindCommand::ToggleHex => "Find: Toggle Hex",
                FindCommand::SelectAllMatches => "Find: Select Every Match",
                FindCommand::ReplaceOne => "Find: Replace One",
                FindCommand::ReplaceAll => "Find: Replace All",
                FindCommand::SwitchField => "Find: Switch Between Find and Replace",
                FindCommand::Close => "Find: Close",
                FindCommand::HistoryOlder => "Find: Previous Search Term",
                FindCommand::HistoryNewer => "Find: Next Search Term",
            },
            Command::FindInFiles => "Search: Find in Files",
            Command::Search(c) => match c {
                SearchCommand::ToggleCase => "Search: Toggle Match Case",
                SearchCommand::ToggleRegex => "Search: Toggle Use Regular Expression",
                SearchCommand::Refresh => "Search: Refresh",
                SearchCommand::FocusEditor => "Search: Back to Editor",
                SearchCommand::FocusResults => "Search: Focus Results",
                SearchCommand::Up => "Search: Select Previous Row",
                SearchCommand::Down => "Search: Select Next Row",
                SearchCommand::PageUp => "Search: Select Row a Page Up",
                SearchCommand::PageDown => "Search: Select Row a Page Down",
                SearchCommand::First => "Search: Select First Row",
                SearchCommand::Last => "Search: Select Last Row",
                SearchCommand::Open => "Search: Open Selected Result",
                SearchCommand::NextResult => "Search: Go to Next Result",
                SearchCommand::PreviousResult => "Search: Go to Previous Result",
                SearchCommand::ToggleDetails => "Search: Toggle Search Details",
                SearchCommand::NextInput => "Search: Focus Next Input",
                SearchCommand::PreviousInput => "Search: Focus Previous Input",
                SearchCommand::ToggleWholeWord => "Search: Toggle Match Whole Word",
                SearchCommand::ToggleIgnored => "Search: Toggle Include Ignored Files",
                SearchCommand::Collapse => "Search: Collapse File",
                SearchCommand::Expand => "Search: Expand File",
                SearchCommand::CollapseAll => "Search: Collapse All",
                SearchCommand::ExpandAll => "Search: Expand All",
                SearchCommand::Dismiss => "Search: Dismiss",
                SearchCommand::ToggleReplace => "Search: Toggle Replace",
                SearchCommand::ReplaceInFiles => "Search: Replace in Files",
                SearchCommand::ReplaceOne => "Search: Replace Selected Result",
                SearchCommand::ReplaceAll => "Search: Replace All",
                SearchCommand::HistoryOlder => "Search: Previous Search Term",
                SearchCommand::HistoryNewer => "Search: Next Search Term",
            },
            Command::TogglePanel => "View: Toggle Panel Visibility",
            Command::ToggleProblems => "View: Toggle Problems",
            Command::Problems(c) => match c {
                ProblemsCommand::Up => "Problems: Select Previous Row",
                ProblemsCommand::Down => "Problems: Select Next Row",
                ProblemsCommand::PageUp => "Problems: Select Row a Page Up",
                ProblemsCommand::PageDown => "Problems: Select Row a Page Down",
                ProblemsCommand::First => "Problems: Select First Row",
                ProblemsCommand::Last => "Problems: Select Last Row",
                ProblemsCommand::Open => "Problems: Open Selected Problem",
                ProblemsCommand::FocusEditor => "Problems: Back to Editor",
                ProblemsCommand::Next => "Go to Next Problem in Files (Error, Warning, Info)",
                ProblemsCommand::Previous => "Go to Previous Problem in Files (Error, Warning, Info)",
            },
            Command::ShowHover => "Show or Focus Hover",
            Command::RevealDefinition => "Go to Definition",
            Command::Locations(c) => match c {
                LocationsCommand::Up => "Locations: Select Previous Row",
                LocationsCommand::Down => "Locations: Select Next Row",
                LocationsCommand::PageUp => "Locations: Select Row a Page Up",
                LocationsCommand::PageDown => "Locations: Select Row a Page Down",
                LocationsCommand::First => "Locations: Select First Row",
                LocationsCommand::Last => "Locations: Select Last Row",
                LocationsCommand::Open => "Locations: Open Selected Location",
                LocationsCommand::FocusEditor => "Locations: Back to Editor",
            },
            Command::TriggerSuggest => "Trigger Suggest",
            Command::TriggerParameterHints => "Trigger Parameter Hints",
            Command::Signature(c) => match c {
                SignatureCommand::Previous => "Signature Help: Show Previous Overload",
                SignatureCommand::Next => "Signature Help: Show Next Overload",
                SignatureCommand::Close => "Signature Help: Hide",
            },
            Command::ContextMenu(c) => match c {
                ContextMenuCommand::Up => "Context Menu: Select Previous",
                ContextMenuCommand::Down => "Context Menu: Select Next",
                ContextMenuCommand::Accept => "Context Menu: Run Selected",
                ContextMenuCommand::Close => "Context Menu: Close",
            },
            Command::QuickFix => "Quick Fix…",
            Command::CodeActions(c) => match c {
                CodeActionCommand::Up => "Code Actions: Select Previous",
                CodeActionCommand::Down => "Code Actions: Select Next",
                CodeActionCommand::Accept => "Code Actions: Apply Selected",
                CodeActionCommand::Close => "Code Actions: Hide",
            },
            Command::Suggest(c) => match c {
                SuggestCommand::Up => "Suggest: Select Previous Suggestion",
                SuggestCommand::Down => "Suggest: Select Next Suggestion",
                SuggestCommand::PageUp => "Suggest: Select Previous Page of Suggestions",
                SuggestCommand::PageDown => "Suggest: Select Next Page of Suggestions",
                SuggestCommand::Accept => "Suggest: Accept Selected Suggestion",
                SuggestCommand::Close => "Suggest: Hide Suggestions",
            },
            Command::GoToReferences => "Go to References",
            Command::RenameSymbol => "Rename Symbol",
            Command::FormatDocument => "Format Document",
            Command::SwitchHeaderSource => "Switch Header/Source",
            Command::ReloadFromDisk => "File: Reload from Disk",
            Command::KeepMine => "File: Keep Mine (Overwrite the Changed File)",
            Command::StageHunk => "Git: Stage Change at Cursor",
            Command::UnstageHunk => "Git: Unstage Change at Cursor",
            Command::RevertHunk => "Git: Revert Change at Cursor",
            Command::StageSelectedRanges => "Git: Stage Selected Ranges",
            Command::UnstageSelectedRanges => "Git: Unstage Selected Ranges",
            Command::RevertSelectedRanges => "Git: Revert Selected Ranges",
            Command::NextChange => "Go to Next Change",
            Command::CompareWithSaved => "File: Compare with Disk",
            Command::CompareActiveFileWith => "File: Compare Active File With…",
            Command::CompareOpenEditors => "File: Compare Open Editors…",
            Command::ApplyChangeToRight => "Diff: Apply Change to Right",
            Command::ApplyChangeToLeft => "Diff: Apply Change to Left",
            Command::ShowFileHistory => "File History: Show",
            Command::RestoreFileHistory => "File History: Restore",
            Command::CompareFileHistory => "File History: Compare",
            Command::OpenFileHistory => "File History: Open",
            Command::RestoreFileHistorySelection => "File History: Restore Selection",
            Command::OpenFileAtCommit => "Git: Open File at Commit",
            Command::OpenChange => "Git: Open Changes",
            Command::ToggleChanges => "Git: Toggle Changes / File",
            Command::StageFile => "Git: Stage File",
            Command::UnstageFile => "Git: Unstage File",
            Command::StageAll => "Git: Stage All Changes",
            Command::DiscardChanges => "Git: Discard Changes",
            Command::DiscardAll => "Git: Discard All Changes",
            Command::ResolveOurs => "Git: Resolve Conflicts Using Ours",
            Command::ResolveTheirs => "Git: Resolve Conflicts Using Theirs",
            Command::UnstageAll => "Git: Unstage All Changes",
            Command::ScmRefresh => "Git: Refresh",
            Command::FocusScm => "View: Show Source Control",
            Command::Scm(c) => match c {
                ScmCommand::Up => "Source Control: Select Previous Row",
                ScmCommand::Down => "Source Control: Select Next Row",
                ScmCommand::PageUp => "Source Control: Select Row a Page Up",
                ScmCommand::PageDown => "Source Control: Select Row a Page Down",
                ScmCommand::First => "Source Control: Select First Row",
                ScmCommand::Last => "Source Control: Select Last Row",
                ScmCommand::Collapse => "Source Control: Collapse",
                ScmCommand::Expand => "Source Control: Expand",
                ScmCommand::Open => "Source Control: Open Changes",
                ScmCommand::Preview => "Source Control: Open Changes, Keep Focus",
                ScmCommand::FocusEditor => "Source Control: Back to Editor",
            },
            Command::Merge(c) => match c {
                MergeCommand::AcceptCurrent => "Merge Conflict: Accept Current",
                MergeCommand::AcceptIncoming => "Merge Conflict: Accept Incoming",
                MergeCommand::AcceptBoth => "Merge Conflict: Accept Both",
                MergeCommand::AcceptNone => "Merge Conflict: Accept None",
                MergeCommand::AcceptAllCurrent => "Merge Conflict: Accept All Current",
                MergeCommand::AcceptAllIncoming => "Merge Conflict: Accept All Incoming",
                MergeCommand::AcceptAllBoth => "Merge Conflict: Accept All Both",
                MergeCommand::Next => "Merge Conflict: Next Conflict",
                MergeCommand::Previous => "Merge Conflict: Previous Conflict",
                MergeCommand::Compare => "Merge Conflict: Compare Current Conflict",
            },
            Command::Spell(c) => match c {
                SpellCommand::Next => "Spelling: Go to Next Problem",
                SpellCommand::Previous => "Spelling: Go to Previous Problem",
                SpellCommand::AddToUser => "Spelling: Add Word to User Dictionary",
                SpellCommand::AddToWorkspace => "Spelling: Add Word to Workspace Dictionary",
                SpellCommand::Ignore => "Spelling: Ignore Word in This File",
                SpellCommand::Toggle => "Spelling: Toggle Spell Check",
                SpellCommand::OpenUserDictionary => "Spelling: Open User Dictionary",
            },
            Command::GitHistory(c) => match c {
                GitHistoryCommand::Up => "Git History: Select Previous Commit",
                GitHistoryCommand::Down => "Git History: Select Next Commit",
                GitHistoryCommand::PageUp => "Git History: Select Commit a Page Up",
                GitHistoryCommand::PageDown => "Git History: Select Commit a Page Down",
                GitHistoryCommand::First => "Git History: Select First Commit",
                GitHistoryCommand::Last => "Git History: Select Last Commit",
                GitHistoryCommand::Open => "Git History: Open Commit",
                GitHistoryCommand::FocusTree => "Git History: Back to the Explorer",
            },
            Command::FileHistory(c) => match c {
                FileHistoryCommand::Up => "File History: Select Previous Entry",
                FileHistoryCommand::Down => "File History: Select Next Entry",
                FileHistoryCommand::PageUp => "File History: Select Entry a Page Up",
                FileHistoryCommand::PageDown => "File History: Select Entry a Page Down",
                FileHistoryCommand::First => "File History: Select First Entry",
                FileHistoryCommand::Last => "File History: Select Last Entry",
                FileHistoryCommand::Open => "File History: Compare Entry",
                FileHistoryCommand::Restore => "File History: Restore Entry",
                FileHistoryCommand::OpenVersion => "File History: Open Entry",
                FileHistoryCommand::FocusTree => "File History: Back to the Explorer",
            },
            Command::Commit(c) => match c {
                CommitCommand::Open => "Commit: Open the File's Changes",
                CommitCommand::OpenFile => "Commit: Open File at Commit",
            },
            Command::PreviousChange => "Go to Previous Change",
            Command::RunTask => "Tasks: Run Task",
            Command::SelectEnvironment => "Tasks: Select Environment…",
            Command::NewShell => "Terminal: New Shell",
            Command::ClaudeNewSession => "Claude: New Session",
            Command::MoveTerminalToEditor => "Terminal: Move Terminal into Editor Area",
            Command::MoveTerminalToArea => "Terminal: Move Terminal into Terminal Area",
            Command::InstallShellIntegration => "Terminal: Install Shell Integration",
            Command::KillTask => "Tasks: Kill Task",
            Command::CloseTask => "Tasks: Close Task Tab",
            Command::OpenRecentWorkspace => "Workspaces: Open Recent Workspace",
            Command::ToggleRenderWhitespace => "View: Toggle Render Whitespace",
            Command::ToggleWordWrap => "View: Toggle Word Wrap",
            Command::IndentUsingSpaces => "Indent Using Spaces",
            Command::IndentUsingTabs => "Indent Using Tabs",
            Command::ChangeTabDisplaySize => "Change Tab Display Size",
            Command::DetectIndentation => "Detect Indentation from Content",
            Command::ConvertIndentationToSpaces => "Convert Indentation to Spaces",
            Command::ConvertIndentationToTabs => "Convert Indentation to Tabs",
            Command::ReopenAsHex => "View: Reopen as Hex",
            Command::OpenMarkdownPreview => "Markdown: Open Preview to the Side",
            Command::ReopenAsText => "View: Reopen as Text",
            Command::ReopenAsImage => "View: Reopen as Image",
            Command::ImageZoomIn => "Image: Zoom In",
            Command::ImageZoomOut => "Image: Zoom Out",
            Command::ImageZoomFit => "Image: Zoom to Fit",
            Command::ImageActualSize => "Image: Actual Size",
            Command::HexToggleInspector => "Hex: Toggle Data Inspector",
            Command::HexToggleByteOrder => "Hex: Toggle Byte Order",
            Command::HexCycleGrouping => "Hex: Cycle Byte Grouping",
            Command::HexFollowPointer => "Hex: Follow Pointer",
            Command::HexCopyAs => "Hex: Copy As…",
            Command::HexCopyValue => "Hex: Copy Value",
            Command::NewUntitledFile => "File: New Untitled File",
            Command::ChangeLanguageMode => "Change Language Mode",
            Command::ToggleBlame => "Git: Toggle Inline Blame",
            Command::NavBack => "Go Back",
            Command::NavForward => "Go Forward",
            Command::OpenToolLog => "Tools: Open Log",
            Command::ClearToolLog => "Tools: Clear Log",
            Command::ShowTools => "Tools: Show",
            Command::ShowReview => "Code Review: Show",
            Command::ReviewRefresh => "Code Review: Refresh",
            Command::ReviewSwitch => "Code Review: Switch Merge Request",
            Command::ReviewNextThread => "Code Review: Next Thread",
            Command::ReviewPrevThread => "Code Review: Previous Thread",
            Command::ReviewComment => "Code Review: Add Comment",
            Command::ReviewSaveComment => "Code Review: Comment as Draft",
            Command::ReviewCancelComment => "Code Review: Cancel Comment",
            Command::ReviewCommentNow => "Code Review: Comment Now",
            Command::ReviewEditDraft => "Code Review: Edit Draft",
            Command::ReviewDeleteDraft => "Code Review: Delete Draft",
            Command::ReviewSubmitComment => "Code Review: Submit Review (Comment)",
            Command::ReviewSubmitApprove => "Code Review: Submit Review (Approve)",
            Command::ReviewSubmitRequestChanges => "Code Review: Submit Review (Request Changes)",
            Command::ReviewReply => "Code Review: Reply",
            Command::ReviewResolve => "Code Review: Resolve / Unresolve Thread",
            Command::ReviewToggleFiles => "Code Review: Toggle Files",
            Command::ReviewEditComment => "Code Review: Edit Comment",
            Command::ReviewDeleteComment => "Code Review: Delete Comment",
            Command::ReviewApplySuggestion => "Code Review: Apply Suggestion",
            Command::ReviewInsertSuggestion => "Code Review: Insert Suggestion",
            Command::ReviewOpenThread => "Code Review: Open Thread",
            Command::ReviewOpenConversation => "Code Review: Open Conversation",
            Command::ReviewOpenOnForge => "Code Review: Open on Forge",
            Command::ReviewWithdraw => "Code Review: Withdraw My Review",
            Command::ReviewDiscardPending => "Code Review: Discard Review",
            Command::ReviewCopyLink => "Code Review: Copy Link",
            Command::ReviewCommentOnMergeRequest => "Code Review: Comment on Merge Request",
            Command::Review(c) => match c {
                ReviewCommand::Up => "Code Review: Select Previous File",
                ReviewCommand::Down => "Code Review: Select Next File",
                ReviewCommand::PageUp => "Code Review: Select File a Page Up",
                ReviewCommand::PageDown => "Code Review: Select File a Page Down",
                ReviewCommand::First => "Code Review: Select First File",
                ReviewCommand::Last => "Code Review: Select Last File",
                ReviewCommand::Open => "Code Review: Open the Selected File",
                ReviewCommand::ToggleViewed => "Code Review: Toggle Viewed",
                ReviewCommand::FocusEditor => "Code Review: Back to Editor",
                ReviewCommand::Delete => "Code Review: Delete the Selected Draft",
            },
            Command::ToggleToolTrace => "Tools: Toggle Protocol Trace",
            Command::RestartServer => "Tools: Restart Server",
            Command::RebuildSyntaxPlugins => "Languages: Rebuild Syntax Plugins",
            Command::Tools(c) => match c {
                ToolsCommand::Up => "Tools: Select Previous Row",
                ToolsCommand::Down => "Tools: Select Next Row",
                ToolsCommand::PageUp => "Tools: Select Row a Page Up",
                ToolsCommand::PageDown => "Tools: Select Row a Page Down",
                ToolsCommand::First => "Tools: Select First Row",
                ToolsCommand::Last => "Tools: Select Last Row",
                ToolsCommand::Open => "Tools: Open the Selected Tool's Log",
                ToolsCommand::FocusEditor => "Tools: Back to Editor",
            },
            Command::Task(c) => match c {
                TaskCommand::ScrollUp => "Tasks: Scroll Up",
                TaskCommand::ScrollDown => "Tasks: Scroll Down",
                TaskCommand::PageUp => "Tasks: Scroll Page Up",
                TaskCommand::PageDown => "Tasks: Scroll Page Down",
                TaskCommand::Top => "Tasks: Scroll to Top",
                TaskCommand::Bottom => "Tasks: Scroll to Bottom",
                TaskCommand::Clear => "Tasks: Clear",
                TaskCommand::FocusEditor => "Tasks: Back to Editor",
            },
            Command::Shell(c) => match c {
                ShellCommand::ScrollUp => "Terminal: Scroll Up",
                ShellCommand::ScrollDown => "Terminal: Scroll Down",
                ShellCommand::PageUp => "Terminal: Scroll Page Up",
                ShellCommand::PageDown => "Terminal: Scroll Page Down",
                ShellCommand::Top => "Terminal: Scroll to Top",
                ShellCommand::Bottom => "Terminal: Scroll to Bottom",
                ShellCommand::Clear => "Terminal: Clear",
            },
            Command::TermSearch(c) => match c {
                TermSearchCommand::Open => "Terminal: Find",
                TermSearchCommand::Next => "Terminal: Find Next",
                TermSearchCommand::Previous => "Terminal: Find Previous",
                TermSearchCommand::ToggleCase => "Terminal: Toggle Find Case Sensitivity",
                TermSearchCommand::Close => "Terminal: Close Find",
            },
        };
        s.into()
    }
}

fn column_motion_name(m: ColumnMotion) -> &'static str {
    match m {
        ColumnMotion::Left => "Left",
        ColumnMotion::Right => "Right",
        ColumnMotion::Up => "Up",
        ColumnMotion::Down => "Down",
        ColumnMotion::PageUp => "PageUp",
        ColumnMotion::PageDown => "PageDown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_round_trip() {
        let all = Command::all();
        let names: std::collections::HashSet<String> = all.iter().map(Command::name).collect();
        assert_eq!(names.len(), all.len(), "duplicate command names");
        for c in &all {
            assert_eq!(Command::from_name(&c.name()), Some(*c));
        }
        assert_eq!(Command::from_name("file.nope"), None);
    }

    /// Which variant a command is. No wildcard arm: a new variant won't compile until it's
    /// added here, and then `all_lists_every_variant` fails until it's in `Command::all()`.
    fn variant(c: Command) -> u8 {
        match c {
            Command::Move { .. } => 0,
            Command::DeleteLeft => 1,
            Command::DeleteRight => 2,
            Command::DeleteWordLeft => 3,
            Command::DeleteWordRight => 4,
            Command::DeleteToLineStart => 5,
            Command::InsertNewline => 6,
            Command::InsertTab => 7,
            Command::SelectAll => 8,
            Command::CancelSelection => 9,
            Command::Undo => 10,
            Command::Redo => 11,
            Command::Copy => 12,
            Command::Cut => 13,
            Command::Paste => 14,
            Command::Save => 15,
            Command::SaveAs => 117,
            Command::SaveAll => 118,
            Command::CopyPath => 126,
            Command::CopyRelativePath => 127,
            Command::RevealInFinder => 137,
            Command::Quit => 16,
            Command::NewWindow => 197,
            Command::CloseWindow => 198,
            Command::CloseTab => 17,
            Command::CloseOtherTabs => 195,
            Command::CloseAllTabs => 196,
            Command::CloseSavedTabs => 203,
            Command::OpenTab(_) => 204,
            Command::ReopenClosedTab => 142,
            Command::NextTab => 18,
            Command::PrevTab => 19,
            Command::ToggleSidebar => 20,
            Command::FocusExplorer => 21,
            Command::FocusGroup(_) => 22,
            Command::FocusTerminal(_) => 22,
            Command::FocusNextGroup => 123,
            Command::FocusPreviousGroup => 124,
            Command::SplitRight => 23,
            Command::SplitDown => 24,
            Command::Explorer(_) => 25,
            Command::ShowCommands => 26,
            Command::CheatSheet => 113,
            Command::QuickOpen => 27,
            Command::GoToLine => 28,
            Command::GoToSymbol => 199,
            Command::GoToWorkspaceSymbol => 200,
            Command::TriggerParameterHints => 201,
            Command::Signature(_) => 202,
            Command::ManageWorkspaceTrust => 29,
            Command::OpenLogFile => 30,
            Command::SetLogLevel => 31,
            Command::About => 150,
            Command::Palette(_) => 32,
            Command::AddNextMatch => 33,
            Command::SelectAllMatches => 34,
            Command::SkipToNextMatch => 35,
            Command::CursorUndo => 36,
            Command::AddCursorAbove => 37,
            Command::AddCursorBelow => 38,
            Command::CursorsAtLineEnds => 39,
            Command::ColumnSelect(_) => 40,
            Command::MoveLinesUp => 41,
            Command::MoveLinesDown => 42,
            Command::CopyLinesUp => 43,
            Command::CopyLinesDown => 44,
            Command::OpenFind => 45,
            Command::OpenReplace => 46,
            Command::Find(_) => 47,
            Command::FindInFiles => 48,
            Command::Search(_) => 49,
            Command::CommentLine => 50,
            Command::DeleteLine => 142,
            Command::SelectLine => 143,
            Command::JoinLines => 144,
            Command::InsertLineBelow => 145,
            Command::InsertLineAbove => 146,
            Command::OpenUserSettings => 51,
            Command::OpenWorkspaceSettings => 139,
            Command::KeyboardShortcuts => 122,
            Command::TogglePanel => 52,
            Command::ToggleProblems => 53,
            Command::Problems(_) => 54,
            Command::ShowHover => 55,
            Command::RevealDefinition => 56,
            Command::Locations(_) => 57,
            Command::TriggerSuggest => 58,
            Command::Suggest(_) => 59,
            Command::GoToReferences => 60,
            Command::RenameSymbol => 61,
            Command::FormatDocument => 62,
            Command::SwitchHeaderSource => 205,
            Command::ReloadFromDisk => 63,
            Command::KeepMine => 64,
            Command::StageHunk => 65,
            Command::UnstageHunk => 66,
            Command::RevertHunk => 85,
            Command::StageSelectedRanges => 178,
            Command::UnstageSelectedRanges => 179,
            Command::RevertSelectedRanges => 180,
            Command::NextChange => 67,
            Command::PreviousChange => 68,
            Command::CompareWithSaved => 69,
            Command::OpenChange => 70,
            Command::StageFile => 71,
            Command::UnstageFile => 72,
            Command::StageAll => 73,
            Command::UnstageAll => 74,
            Command::FocusScm => 75,
            Command::Scm(_) => 76,
            Command::Merge(_) => 121,
            Command::ShowFileHistory => 77,
            Command::RestoreFileHistory => 78,
            Command::CompareFileHistory => 147,
            Command::OpenFileHistory => 187,
            Command::OpenFileAtCommit => 188,
            Command::RestoreFileHistorySelection => 189,
            Command::RunTask => 79,
            Command::SelectEnvironment => 140,
            Command::NewShell => 119,
            Command::ClaudeNewSession => 171,
            Command::InstallShellIntegration => 125,
            Command::KillTask => 80,
            Command::CloseTask => 81,
            Command::Task(_) => 82,
            Command::Shell(_) => 120,
            Command::TermSearch(_) => 141,
            Command::OpenRecentWorkspace => 83,
            Command::ToggleRenderWhitespace => 84,
            Command::ToggleBlame => 85,
            Command::NavBack => 86,
            Command::NavForward => 87,
            Command::OpenToolLog => 88,
            Command::ClearToolLog => 89,
            Command::ShowTools => 90,
            Command::Tools(_) => 91,
            Command::ShowReview => 151,
            Command::ReviewRefresh => 152,
            Command::ReviewSwitch => 153,
            Command::ReviewNextThread => 155,
            Command::ReviewPrevThread => 156,
            Command::ReviewComment => 157,
            Command::ReviewSaveComment => 158,
            Command::ReviewCancelComment => 159,
            Command::ReviewEditDraft => 160,
            Command::ReviewDeleteDraft => 161,
            Command::ReviewSubmitComment => 162,
            Command::ReviewSubmitApprove => 163,
            Command::ReviewSubmitRequestChanges => 164,
            Command::ReviewReply => 165,
            Command::ReviewResolve => 166,
            Command::ReviewToggleFiles => 171,
            Command::ReviewEditComment => 167,
            Command::ReviewDeleteComment => 168,
            Command::ReviewApplySuggestion => 169,
            Command::ReviewInsertSuggestion => 170,
            Command::ReviewFormat(_) => 191,
            Command::ReviewOpenThread => 181,
            Command::ReviewOpenConversation => 182,
            Command::ReviewCommentOnMergeRequest => 183,
            Command::ReviewOpenOnForge => 184,
            Command::ReviewCopyLink => 185,
            Command::ReviewWithdraw => 186,
            Command::ReviewDiscardPending => 187,
            Command::ReviewCommentNow => 190,
            Command::Review(_) => 154,
            Command::ToggleToolTrace => 92,
            Command::RestartServer => 93,
            Command::RebuildSyntaxPlugins => 114,
            Command::GitHistory(_) => 94,
            Command::FileHistory(_) => 148,
            Command::Commit(_) => 95,
            Command::IndentLines => 96,
            Command::OutdentLines => 97,
            Command::ToggleChanges => 98,
            Command::MoveTabToNextGroup => 99,
            Command::MoveTabToPreviousGroup => 100,
            Command::MoveTabLeft => 101,
            Command::MoveTabRight => 102,
            Command::QuickFix => 103,
            Command::CodeActions(_) => 104,
            Command::ContextMenu(_) => 138,
            Command::ReopenAsHex => 105,
            Command::OpenMarkdownPreview => 139,
            Command::ReopenAsText => 106,
            Command::ReopenAsImage => 206,
            Command::ImageZoomIn => 207,
            Command::ImageZoomOut => 208,
            Command::ImageZoomFit => 209,
            Command::ImageActualSize => 210,
            Command::HexToggleInspector => 172,
            Command::HexToggleByteOrder => 173,
            Command::HexCopyValue => 174,
            Command::HexCycleGrouping => 175,
            Command::HexFollowPointer => 176,
            Command::HexCopyAs => 177,
            Command::NewUntitledFile => 115,
            Command::ChangeLanguageMode => 116,
            Command::IndentUsingSpaces => 107,
            Command::IndentUsingTabs => 108,
            Command::ChangeTabDisplaySize => 109,
            Command::DetectIndentation => 110,
            Command::ConvertIndentationToSpaces => 111,
            Command::ConvertIndentationToTabs => 112,
            Command::ToggleWordWrap => 128,
            Command::MoveTerminalToEditor => 129,
            Command::MoveTerminalToArea => 130,
            Command::DiscardChanges => 131,
            Command::DiscardAll => 132,
            Command::ResolveOurs => 192,
            Command::ResolveTheirs => 193,
            Command::ScmRefresh => 194,
            Command::CompareActiveFileWith => 133,
            Command::CompareOpenEditors => 134,
            Command::ApplyChangeToRight => 135,
            Command::ApplyChangeToLeft => 136,
            Command::Spell(_) => 149,
        }
    }
    const VARIANTS: u8 = 206;

    #[test]
    fn all_lists_every_variant() {
        let all = Command::all();
        let seen: std::collections::BTreeSet<u8> = all.iter().map(|c| variant(*c)).collect();
        let missing: Vec<u8> = (0..VARIANTS).filter(|v| !seen.contains(v)).collect();
        assert!(missing.is_empty(), "Command::all() lacks variants {missing:?}");
        // And every payload: each motion both ways, each explorer and palette key.
        let count = |v: u8| all.iter().filter(|c| variant(**c) == v).count();
        assert_eq!(count(0), Motion::ALL.len() * 2);
        assert_eq!(count(25), ExplorerCommand::ALL.len());
        assert_eq!(count(32), PaletteCommand::ALL.len());
        assert_eq!(count(40), ColumnMotion::ALL.len());
        assert_eq!(count(47), FindCommand::ALL.len());
        assert_eq!(count(49), SearchCommand::ALL.len());
        assert_eq!(count(54), ProblemsCommand::ALL.len());
        assert_eq!(count(57), LocationsCommand::ALL.len());
        assert_eq!(count(59), SuggestCommand::ALL.len());
        assert_eq!(count(202), SignatureCommand::ALL.len());
        assert_eq!(count(104), CodeActionCommand::ALL.len());
        assert_eq!(count(76), ScmCommand::ALL.len());
        assert_eq!(count(121), MergeCommand::ALL.len());
        assert_eq!(count(149), SpellCommand::ALL.len());
        assert_eq!(count(94), GitHistoryCommand::ALL.len());
        assert_eq!(count(148), FileHistoryCommand::ALL.len());
        assert_eq!(count(95), CommitCommand::ALL.len());
        assert_eq!(count(82), TaskCommand::ALL.len());
        assert_eq!(count(120), ShellCommand::ALL.len());
        assert_eq!(count(141), TermSearchCommand::ALL.len());
        assert_eq!(count(91), ToolsCommand::ALL.len());
        assert_eq!(count(154), ReviewCommand::ALL.len());
    }

    #[test]
    fn titles_are_unique() {
        let all = Command::all();
        let titles: std::collections::HashSet<String> = all.iter().map(Command::title).collect();
        assert_eq!(titles.len(), all.len(), "two commands share a palette title");
    }
}
