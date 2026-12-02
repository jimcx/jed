//! The Code Review panel as a neutral row model, shared by both frontends: `side_review` works out
//! what the panel shows in a body of `rows` rows (lines of text above FILES, the files list, the
//! CONVERSATIONS and PENDING sections with their divider, header and rows) and the text of each
//! row; the frontend only paints it and maps its pointer to `ReviewPart`s. The text helpers
//! (`wrap`, `truncate`, the counts line, a conversation row's parts, a draft's status) are used by
//! `ui/review.rs` too, so both say the same words. Geometry is in rows from the body's top: the
//! `top` lines, FILES' header (`files_h` rows in all), then each section's `height`.

use unicode_width::UnicodeWidthStr;

use crate::command::Command;
use crate::forge::{ApprovalState, MrState};
use crate::review::{Content, Pane, Review, ReviewState};
use crate::review_anchor::Placement;
use crate::review_drafts::{Draft, DraftRow};
use crate::side_sections::{split, split_collapsed};

/// What a line above FILES is (the frontend picks its colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopKind {
    /// A failed lookup's error, or a Files / comments error.
    Error,
    /// The reason there is no merge request (dim).
    Message,
    /// `!42 title`; the summary row (selectable).
    Title,
    /// Branches, counts.
    Dim,
    /// `✓ approved by ..` / `✗ changes requested by ..`, with their theme key.
    Verdict(&'static str),
    /// The head banner (an error colour).
    Banner,
}

/// One line above FILES.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopLine {
    pub text: String,
    pub kind: TopKind,
    /// The title's `‹n/m›` switcher: its character range in `text`.
    pub switcher: Option<std::ops::Range<usize>>,
    /// The summary is selected (a `Title` line only).
    pub selected: bool,
}

/// How a selected row shows: the panel has the keys and the section is the one, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sel {
    Active,
    Inactive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    pub path: String,
    pub status: char,
    /// The `review.*` theme key of the status letter.
    pub status_key: &'static str,
    pub viewed: bool,
    pub additions: usize,
    pub deletions: usize,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesSection {
    /// ` ▾ FILES` / ` ▸ FILES`.
    pub header: String,
    pub header_selected: bool,
    pub collapsed: bool,
    /// Why the list is empty (wrapped, one row per line, under the header).
    pub error: Vec<String>,
    /// The rows the list got (0 collapsed or squeezed out).
    pub list_rows: usize,
    /// The visible rows.
    pub rows: Vec<FileRow>,
    pub count: usize,
    pub scroll: usize,
    pub sel: Sel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvRow {
    pub glyph: &'static str,
    pub glyph_key: &'static str,
    pub label: String,
    pub tag: String,
    /// The first line of the comment.
    pub first: String,
    pub faded: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvSection {
    /// Rows of the section: divider, header and body.
    pub height: usize,
    pub header: String,
    pub collapsed: bool,
    /// The comments' error, one row under the header.
    pub error: Option<String>,
    /// The visible rows, each two rows tall.
    pub rows: Vec<ConvRow>,
    /// The first visible row and all rows.
    pub top: usize,
    pub len: usize,
    pub sel: Sel,
}

/// How a draft's second part reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    Failed,
    Held,
    Normal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLine {
    pub place: String,
    pub status: String,
    pub state: DraftState,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSection {
    pub height: usize,
    pub header: String,
    pub collapsed: bool,
    /// The submit buttons, flowed onto rows by the panel's width (one `Vec` per row).
    pub buttons: Vec<Vec<(String, Command)>>,
    pub rows: Vec<DraftLine>,
    pub top: usize,
    pub len: usize,
    pub sel: Sel,
}

/// What the panel shows in its body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideReview {
    /// Lines above FILES: errors, the message or the summary.
    pub top: Vec<TopLine>,
    /// FILES' rows (header included); 0 when there is no room or no merge request.
    pub files_h: usize,
    pub files: Option<FilesSection>,
    pub conv: Option<ConvSection>,
    pub pending: Option<PendingSection>,
}

impl SideReview {
    /// The body row of FILES' list start (under the header and its error).
    pub fn files_list_first(&self) -> usize {
        self.top.len() + 1 + self.files.as_ref().map_or(0, |f| f.error.len())
    }

    /// The body row where the CONVERSATIONS section starts (its divider).
    pub fn conv_first(&self) -> usize {
        self.top.len() + self.files_h
    }

    /// The body row where PENDING starts (its divider).
    pub fn pending_first(&self) -> usize {
        self.conv_first() + self.conv.as_ref().map_or(0, |c| c.height)
    }
}

/// What the panel needs from the app besides the review's own state.
#[derive(Debug, Clone, Copy)]
pub struct ReviewEnv<'a> {
    /// The side panel has the keyboard.
    pub focused: bool,
    /// Local HEAD's commit (the head banner compares it).
    pub local_head: Option<&'a str>,
    /// The forge's name once a pending review is open on it.
    pub pending_on: Option<&'static str>,
    pub forge_name: Option<&'static str>,
    pub drafts_on_forge: bool,
}

/// What the panel shows in a body `body` rows tall and `cols` wide. Sets the lists' heights (as
/// drawing does) and keeps the files selection on its file. `None` leaves the text whole (the GUI
/// truncates it itself in its UI font).
pub fn side_review(state: &mut ReviewState, env: ReviewEnv, body: usize, cols: Option<usize>) -> SideReview {
    let width = cols.unwrap_or(usize::MAX).max(8);
    let mut out = SideReview::default();
    let put = |out: &mut SideReview, text: &str, kind: TopKind| {
        for line in wrap(text, width.saturating_sub(2)) {
            if out.top.len() < body {
                out.top.push(TopLine {
                    text: line,
                    kind,
                    switcher: None,
                    selected: false,
                });
            }
        }
    };
    if let Some(e) = &state.error {
        put(&mut out, e, TopKind::Error);
    }
    let Content::Loaded(review) = &state.content else {
        let message = match &state.content {
            Content::Empty(e) => e.text(),
            _ if state.loading => "Looking for a merge request…".into(),
            _ if state.error.is_some() => String::new(),
            _ => "No merge request looked up yet.".into(),
        };
        put(&mut out, &message, TopKind::Message);
        return out;
    };

    // The summary.
    let (title, mark) = title_line(review);
    let shown = truncate(&title, width.saturating_sub(2));
    let mut line = TopLine {
        text: shown.clone(),
        kind: TopKind::Title,
        switcher: None,
        selected: state.view.summary,
    };
    if !mark.is_empty() && shown.ends_with(&mark) {
        let end = shown.chars().count();
        line.switcher = Some(end - mark.chars().count()..end);
    }
    if out.top.len() < body {
        out.top.push(line);
    }
    let branches = format!("{} → {}", review.mr.head.name, review.mr.base.name);
    put(&mut out, &truncate(&branches, width.saturating_sub(2)), TopKind::Dim);
    let counts = counts_line(review, state.viewed_count());
    put(&mut out, &truncate(&counts, width.saturating_sub(2)), TopKind::Dim);
    let review = state.review().expect("loaded above");
    for (text, key) in verdict_lines(review) {
        put(
            &mut out,
            &truncate(&text, width.saturating_sub(2)),
            TopKind::Verdict(key),
        );
    }
    if let Some(banner) = review.head_banner(env.local_head) {
        put(&mut out, banner, TopKind::Banner);
    }
    let y = out.top.len();
    if y >= body {
        return out;
    }

    // FILES, then CONVERSATIONS and PENDING share the rest.
    let (files_h, conv_h, pending_h) = review_split(state, body - y);
    let drafts = review_drafts(&state.content, &state.drafts);
    let files_collapsed = state.view.files_collapsed;
    out.files_h = files_h;
    let selected_sel = if env.focused { Sel::Active } else { Sel::Inactive };

    let header_selected = files_header_selected(state);
    let Content::Loaded(review) = &state.content else {
        unreachable!()
    };
    let mut files = FilesSection {
        header: format!(" {} FILES", if files_collapsed { '▸' } else { '▾' }),
        header_selected,
        collapsed: files_collapsed,
        error: Vec::new(),
        list_rows: 0,
        rows: Vec::new(),
        count: review.files.len(),
        scroll: 0,
        sel: if state.view.conv.focused || state.view.files_header {
            Sel::Inactive
        } else {
            selected_sel
        },
    };
    let mut used = 1;
    if let Some(e) = &review.files_error {
        for line in wrap(e, width.saturating_sub(2)) {
            if used < files_h {
                files.error.push(line);
                used += 1;
            }
        }
    }
    if used < files_h && !files_collapsed {
        let list = files_h - used;
        let list_files = &review.files;
        state.view.fit(list_files, list);
        let top = state.view.scroll(list_files.len());
        let selected = state.view.selected_row(list_files);
        files.list_rows = list;
        files.scroll = top;
        for (i, file) in list_files.iter().enumerate().skip(top).take(list) {
            let viewed = state.viewed.as_ref().is_some_and(|v| {
                let key = crate::review::Viewed::key(&review.repo, review.mr.number, &file.path);
                v.is_viewed(&key, &file.hash)
            });
            files.rows.push(FileRow {
                path: file.path.clone(),
                status: file.status,
                status_key: status_key(file.status),
                viewed,
                additions: file.additions,
                deletions: file.deletions,
                selected: selected == Some(i),
            });
        }
    }
    out.files = Some(files);

    // CONVERSATIONS: a divider row, the header, two-line rows.
    state.view.conv.fit(0);
    if conv_h > 0 {
        let len = review.conv_len();
        let conv = &mut state.view.conv;
        let mut by = 2;
        let error = review.comments_error.clone().filter(|_| by < conv_h);
        if error.is_some() {
            by += 1;
        }
        let rows = conv_h.saturating_sub(by) / 2;
        conv.fit(rows);
        let top = conv.top(len);
        let selected = conv.selected(len);
        let sel = if conv.focused { selected_sel } else { Sel::Inactive };
        let mut section = ConvSection {
            height: conv_h,
            header: format!(" {} CONVERSATIONS ({len})", if conv.collapsed { '▸' } else { '▾' }),
            collapsed: conv.collapsed,
            error,
            rows: Vec::new(),
            top,
            len,
            sel,
        };
        for i in top..(top + rows).min(len) {
            let mut row = conv_row(review, i);
            row.selected = selected == Some(i);
            section.rows.push(row);
        }
        out.conv = Some(section);
    }

    // PENDING: a divider row, the header, the submit buttons, one-line rows.
    if pending_h > 0 {
        let len = drafts.len();
        let p = &mut state.view.pending;
        let arrow = if p.collapsed { '▸' } else { '▾' };
        let header = match env.pending_on {
            Some(name) => format!(" {arrow} PENDING ({len}, on {name})"),
            None => format!(" {arrow} PENDING ({len})"),
        };
        let mut by = 2;
        let mut buttons = Vec::new();
        if by < pending_h && !p.collapsed {
            let mut row: Vec<(String, Command)> = Vec::new();
            let mut x = 1;
            let right = width.saturating_sub(1);
            for (label, command) in BUTTONS {
                let w = label.width();
                if x + w > right && x > 1 {
                    buttons.push(std::mem::take(&mut row));
                    by += 1;
                    x = 1;
                }
                if by >= pending_h || x + w > right {
                    break;
                }
                row.push((label.to_string(), command));
                x += w + 1;
            }
            if !row.is_empty() {
                buttons.push(row);
            }
            by = (by + 1).min(pending_h);
        }
        let rows = pending_h.saturating_sub(by);
        p.fit(rows);
        let top = p.top(len);
        let selected = p.selected(len);
        let sel = if p.focused { selected_sel } else { Sel::Inactive };
        let collapsed = p.collapsed;
        let mut section = PendingSection {
            height: pending_h,
            header,
            collapsed,
            buttons,
            rows: Vec::new(),
            top,
            len,
            sel,
        };
        for (k, row) in drafts.iter().enumerate().skip(top).take(rows) {
            let failed = state.drafts.errors.get(&row.draft.id);
            let local_why = state.drafts.local_why.get(&row.draft.id);
            let (status, st) = draft_status(row, failed, env.forge_name, env.drafts_on_forge, local_why);
            section.rows.push(DraftLine {
                place: row.draft.place(),
                status,
                state: st,
                selected: selected == Some(k),
            });
        }
        out.pending = Some(section);
    }
    out
}

/// The submit buttons' labels and commands, in order.
pub const BUTTONS: [(&str, Command); 3] = [
    (" Submit ", Command::ReviewSubmitComment),
    (" Approve ", Command::ReviewSubmitApprove),
    (" Request Changes ", Command::ReviewSubmitRequestChanges),
];

/// The theme key of a file's status letter.
pub fn status_key(status: char) -> &'static str {
    match status {
        'A' => "review.added",
        'D' => "review.deleted",
        'R' | 'C' => "review.renamed",
        _ => "review.modified",
    }
}

/// The summary's text (`!42 Draft: title  ‹1/3›`) and its switcher mark (empty with one candidate).
pub fn title_line(review: &Review) -> (String, String) {
    let (n, of) = review.position();
    let mark = if of > 1 {
        format!("  ‹{n}/{of}›")
    } else {
        String::new()
    };
    let draft = if review.mr.draft { "Draft: " } else { "" };
    (format!("!{} {draft}{}{mark}", review.mr.number, review.mr.title), mark)
}

/// `3 files · 1 viewed · 2 unresolved · open`.
pub fn counts_line(review: &Review, viewed: usize) -> String {
    let files = review.files.len();
    let unresolved = review.unresolved();
    let state = match review.mr.state {
        MrState::Open => "open",
        MrState::Closed => "closed",
        MrState::Merged => "merged",
    };
    let mut counts = format!("{files} file{}", if files == 1 { "" } else { "s" });
    if viewed > 0 {
        counts.push_str(&format!(" · {viewed} viewed"));
    }
    if unresolved > 0 {
        counts.push_str(&format!(" · {unresolved} unresolved"));
    }
    counts.push_str(&format!(" · {state}"));
    counts
}

/// The approval lines with their theme keys.
pub fn verdict_lines(review: &Review) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for (state, mark, what, key) in [
        (ApprovalState::Approved, '✓', "approved", "review.approved"),
        (
            ApprovalState::ChangesRequested,
            '✗',
            "changes requested",
            "review.changesRequested",
        ),
    ] {
        let names: Vec<&str> = review
            .approvals
            .iter()
            .filter(|a| a.state == state)
            .map(|a| a.author.as_str())
            .collect();
        if !names.is_empty() {
            out.push((format!("{mark} {what} by {}", names.join(", ")), key));
        }
    }
    out
}

/// CONVERSATIONS row `i` (a thread, then the merge request's own comments), not selected.
pub fn conv_row(review: &Review, i: usize) -> ConvRow {
    let (glyph, glyph_key, label, tag, first, faded) = match review.threads.get(i) {
        Some(t) => {
            let c = t.thread.comments.first();
            let (glyph, key) = if t.thread.resolved {
                ("✓", "review.resolved")
            } else {
                ("●", "review.unresolved")
            };
            let a = &t.thread.anchor;
            // A placed thread says "newer commit" before the forge's own outdated flag.
            let (tag, faded): (String, bool) = match t.place {
                Placement::Placed { .. } if t.behind => ("newer commit".into(), true),
                Placement::Placed { .. } => (
                    t.outdated_on(review.kind)
                        .map_or_else(String::new, |f| format!("outdated on {f}")),
                    false,
                ),
                Placement::Outdated => ("outdated".into(), true),
                Placement::Missing => ("no commit".into(), true),
            };
            (
                glyph,
                key,
                format!("{}:{}  {}", a.path, a.start_line, c.map_or("", |c| c.author.as_str())),
                tag,
                c.map_or("", |c| c.body.as_str()),
                faded,
            )
        }
        None => {
            let c = &review.conversation[i - review.threads.len()];
            (
                "○",
                "review.resolved",
                format!("{}  (merge request)", c.author),
                String::new(),
                c.body.as_str(),
                false,
            )
        }
    };
    ConvRow {
        glyph,
        glyph_key,
        label,
        tag,
        first: first.lines().next().unwrap_or("").trim().to_string(),
        faded,
        selected: false,
    }
}

/// A draft row's second part (after its place) and how it reads: its failure, why it is held
/// back, or its tags, where it is kept and the first line of its body.
pub fn draft_status(
    row: &DraftRow,
    failed: Option<&String>,
    forge: Option<&str>,
    drafts_on_forge: bool,
    local_why: Option<&String>,
) -> (String, DraftState) {
    match row.held {
        _ if failed.is_some() => (
            format!("failed: {}", failed.map_or("", |e| e.as_str())),
            DraftState::Failed,
        ),
        Some(why) => (format!("held back: {why}"), DraftState::Held),
        None => (
            format!(
                "{}{}{}",
                row.draft.tags(),
                where_tag(row.draft, forge, drafts_on_forge, local_why),
                row.draft.body.lines().next().unwrap_or("").trim()
            ),
            DraftState::Normal,
        ),
    }
}

/// Where a draft is kept, before its text: `on GitHub · ` once the forge has it, `local only: why · `
/// when it was refused (`local only · ` for any other draft that isn't on it), nothing with
/// the setting off (Claude's drafts carry their `[claude]` tag before it).
pub fn where_tag(d: &Draft, forge: Option<&str>, on: bool, why: Option<&String>) -> String {
    if let (Some(_), Some(name)) = (&d.forge, forge) {
        format!("on {name} · ")
    } else if let Some(why) = why {
        format!("local only: {why} · ")
    } else if on {
        "local only · ".into()
    } else {
        String::new()
    }
}

/// `s` cut to `width` columns, ending in `…` when it was.
pub fn truncate(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used + w + 1 > width {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}

/// `s` broken into lines of at most `width` columns at spaces (a longer word is cut).
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(4);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && line.width() + 1 + word.width() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        while line.width() > width {
            let mut used = 0;
            let cut = line
                .chars()
                .take_while(|c| {
                    used += unicode_width::UnicodeWidthChar::width(*c).unwrap_or(0);
                    used <= width
                })
                .collect::<String>();
            line = line[cut.len()..].to_string();
            lines.push(cut);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The pending drafts of the loaded review, in PENDING's order.
pub fn review_drafts<'a>(content: &'a Content, drafts: &'a crate::review::Drafts) -> Vec<DraftRow<'a>> {
    match content {
        Content::Loaded(r) => drafts.rows(r),
        _ => Vec::new(),
    }
}

/// The rows the panel's lists share under its summary (`region` rows): FILES' height (header
/// included) and the heights of CONVERSATIONS and PENDING (0 for a section not shown). Fits the
/// lists' scroll first. Both frontends lay the sections out through it.
pub fn review_split(state: &mut ReviewState, region: usize) -> (usize, usize, usize) {
    let sections = state.sections();
    state.view.conv.fit(0);
    state.view.pending.fit(0);
    let wishes = sections.iter().map(|s| s.1).collect::<Vec<_>>();
    let region = region.min(usize::from(u16::MAX)) as u16;
    let (files_h, heights) = if state.view.files_collapsed {
        split_collapsed(region, &wishes)
    } else {
        split(region, &wishes)
    };
    let height_of = |pane: Pane| {
        sections
            .iter()
            .zip(&heights)
            .find(|(s, _)| s.0 == pane)
            .map_or(0, |(_, h)| usize::from(*h))
    };
    (
        usize::from(files_h),
        height_of(Pane::Conversations),
        height_of(Pane::Pending),
    )
}

/// Whether FILES' header carries the selection (the section is collapsed or its header was
/// moved to, and nothing above or below holds it).
pub fn files_header_selected(state: &ReviewState) -> bool {
    (state.view.files_collapsed || state.view.files_header)
        && !state.view.summary
        && !state.view.conv.focused
        && !state.view.pending.focused
}

/// A loaded review for frontend tests (jed-gui's), without a forge: `files` changed files
/// (`dir/f0.rs`, …), `threads` line threads, one merge request comment and `drafts` pending
/// drafts, in `state` with its drafts store. The merge request is `!7` on `git.example.com`.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn demo_review(state: &mut ReviewState, files: usize, threads: usize, drafts: usize) {
    use crate::forge::{Anchor, BranchRef, Comment, MergeRequest, RepoRef, Side, Thread};
    use crate::git::range::FileChange;
    use crate::review::ThreadRow;
    use crate::review_drafts::DraftStore;
    let comment = |author: &str, body: &str| Comment {
        id: "1".into(),
        author: author.into(),
        body: body.into(),
        created_at: String::new(),
        updated_at: String::new(),
        url: String::new(),
    };
    let repo = RepoRef {
        host: "git.example.com".into(),
        path: "alice/project".into(),
    };
    let review = Review {
        repo: repo.clone(),
        mr: MergeRequest {
            number: 7,
            title: "Add a thing".into(),
            body: String::new(),
            state: MrState::Open,
            draft: false,
            author: "alice".into(),
            url: String::new(),
            base: BranchRef {
                name: "main".into(),
                sha: "b".into(),
            },
            head: BranchRef {
                name: "feature".into(),
                sha: "a".into(),
            },
            head_repo: None,
            merge_base: None,
        },
        candidates: vec![7],
        merge_base: None,
        files: (0..files)
            .map(|i| FileChange {
                path: format!("dir/f{i}.rs"),
                old_path: None,
                status: 'M',
                additions: i + 1,
                deletions: i,
                hash: format!("h{i}"),
            })
            .collect(),
        files_error: None,
        threads: (0..threads)
            .map(|i| ThreadRow {
                thread: Thread {
                    id: format!("t{i}"),
                    anchor: Anchor {
                        path: "dir/f0.rs".into(),
                        side: Side::Right,
                        start_line: i as u32 + 1,
                        end_line: i as u32 + 1,
                        commit: "a".into(),
                    },
                    resolved: false,
                    outdated: false,
                    comments: vec![comment("bob", "Please rename this")],
                    hunk: None,
                },
                place: Placement::Outdated,
                code: None,
                behind: false,
            })
            .collect(),
        conversation: vec![comment("carol", "Looks fine")],
        approvals: Vec::new(),
        comments_error: None,
        relation: Default::default(),
        mcp_read_only: false,
        kind: crate::forge::Kind::Gitea,
        allow_http: false,
        hunks: Default::default(),
        pending: None,
        pending_error: None,
    };
    let key = DraftStore::key(&repo, 7);
    let mut store = DraftStore::default();
    for i in 0..drafts {
        store.add(
            &key,
            Draft::new(
                format!("dir/f{i}.rs"),
                true,
                1,
                1,
                "a".into(),
                Vec::new(),
                format!("Draft {i}"),
            ),
        );
    }
    state.content = Content::Loaded(Box::new(review));
    state.drafts.store = Some(store);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_breaks_at_spaces_and_cuts_long_words() {
        assert_eq!(wrap("one two three", 7), vec!["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert!(wrap("", 10).is_empty());
    }

    #[test]
    fn truncate_ends_in_an_ellipsis() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
    }

    #[test]
    fn a_draft_says_where_it_is_kept() {
        use crate::review_drafts::ForgeDraft;
        let mut d = Draft::new("p".into(), true, 1, 1, "c".into(), vec![], "b".into());
        assert_eq!(where_tag(&d, Some("GitHub"), false, None), "");
        assert_eq!(where_tag(&d, Some("GitHub"), true, None), "local only · ");
        let why = "no".to_string();
        assert_eq!(where_tag(&d, Some("GitHub"), true, Some(&why)), "local only: no · ");
        d.forge = Some(ForgeDraft {
            review_id: "1".into(),
            comment_id: "2".into(),
        });
        assert_eq!(where_tag(&d, Some("GitHub"), true, None), "on GitHub · ");
        d.forge = None;
        d.by_claude = true;
        assert_eq!(where_tag(&d, Some("GitHub"), true, None), "local only · ");
    }

    #[test]
    fn an_empty_state_is_a_wrapped_message() {
        let mut state = ReviewState::default();
        let env = ReviewEnv {
            focused: false,
            local_head: None,
            pending_on: None,
            forge_name: None,
            drafts_on_forge: false,
        };
        let m = side_review(&mut state, env, 10, Some(20));
        assert_eq!(m.top.len(), 2, "{:?}", m.top);
        assert!(m.top.iter().all(|l| l.kind == TopKind::Message));
        assert!(m.files.is_none());
    }
}
