//! What the pointer is over, in the app's own terms: a frontend-neutral mouse vocabulary.
//!
//! A frontend resolves the pointer to a [`MouseTarget`] (the TUI from the last frame's `HitMap`
//! in `app/mouse_hit.rs`; a pixel frontend from its element geometry) and calls
//! `App::mouse_on(target, action)`; a divider is named by its `DividerId` (a tree path and direction), not its cells. While a drag is in progress it resolves a [`DragPoint`] for
//! `App::drag_move` / `drag_end` instead. Positions are model-level (a line and byte, a list
//! row's key, a cell inside a view's own grid), never a screen rect: nothing here knows how
//! anything is drawn. No app state, no drawing.

use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};

use crate::app::tab_drag::TabDrop;
use crate::buffer::pos::{ByteIdx, DisplayCol};
use crate::command::{Command, SearchCommand};
use crate::disk::BannerAction;
use crate::find::Field;
use crate::layout::{DividerId, GroupId, MergeButton, PanelTab, ScrollTarget, SidePanel};
use crate::search_view::Input;
use crate::tasks::RunId;

/// Terminal rows a wheel step scrolls (one wheel notch).
pub const WHEEL_LINES: isize = 3;
/// Columns a sideways wheel step scrolls (and a diff's Left / Right).
pub const SIDE_STEP: isize = 4;

/// A pointer button, the back / forward ones included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

/// What a pointer event is, in both frontends' shared terms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerKind {
    Down(Button),
    Up(Button),
    /// Movement: `button` is the one held during a button-motion drag (`None`: any motion).
    Move {
        button: Option<Button>,
    },
    /// The wheel: `x` columns and `y` rows (negative: left / up), in fractional lines. A pixel
    /// frontend divides its pixels by its cell to get them.
    Wheel {
        x: f32,
        y: f32,
    },
}

impl From<MouseButton> for Button {
    fn from(button: MouseButton) -> Self {
        match button {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            MouseButton::Right => Button::Right,
            MouseButton::Back => Button::Back,
            MouseButton::Forward => Button::Forward,
        }
    }
}

impl From<Button> for MouseButton {
    fn from(button: Button) -> Self {
        match button {
            Button::Left => MouseButton::Left,
            Button::Middle => MouseButton::Middle,
            Button::Right => MouseButton::Right,
            Button::Back => MouseButton::Back,
            Button::Forward => MouseButton::Forward,
        }
    }
}

/// A terminal event's kind as the shared kind, with a wheel notch's `WHEEL_LINES` rows (a
/// sideways one's `SIDE_STEP` columns).
impl From<MouseEventKind> for PointerKind {
    fn from(kind: MouseEventKind) -> Self {
        match kind {
            MouseEventKind::Down(b) => PointerKind::Down(b.into()),
            MouseEventKind::Up(b) => PointerKind::Up(b.into()),
            MouseEventKind::Drag(b) => PointerKind::Move { button: Some(b.into()) },
            MouseEventKind::Moved => PointerKind::Move { button: None },
            MouseEventKind::ScrollUp => PointerKind::Wheel {
                x: 0.0,
                y: -(WHEEL_LINES as f32),
            },
            MouseEventKind::ScrollDown => PointerKind::Wheel {
                x: 0.0,
                y: WHEEL_LINES as f32,
            },
            MouseEventKind::ScrollLeft => PointerKind::Wheel {
                x: -(SIDE_STEP as f32),
                y: 0.0,
            },
            MouseEventKind::ScrollRight => PointerKind::Wheel {
                x: SIDE_STEP as f32,
                y: 0.0,
            },
        }
    }
}

/// The crossterm kind for the terminal protocol (`tasks::mouse::encode`), which carries a wheel's
/// direction only (a vertical wheel wins over a sideways one).
impl From<PointerKind> for MouseEventKind {
    fn from(kind: PointerKind) -> Self {
        match kind {
            PointerKind::Down(b) => MouseEventKind::Down(b.into()),
            PointerKind::Up(b) => MouseEventKind::Up(b.into()),
            PointerKind::Move { button: Some(b) } => MouseEventKind::Drag(b.into()),
            PointerKind::Move { button: None } => MouseEventKind::Moved,
            PointerKind::Wheel { x, y, .. } => match (y < 0.0, y > 0.0, x < 0.0, x > 0.0) {
                (true, ..) => MouseEventKind::ScrollUp,
                (_, true, ..) => MouseEventKind::ScrollDown,
                (_, _, true, _) => MouseEventKind::ScrollLeft,
                (_, _, _, true) => MouseEventKind::ScrollRight,
                _ => MouseEventKind::ScrollDown,
            },
        }
    }
}

/// One pointer event, as the frontend reports it besides what it is over. It carries no cell: a
/// terminal frontend keeps the pointer's cell itself (the click tracker) and supplies it to the
/// few places that need one (a drag's point, a menu anchor); a pixel frontend places its own popups.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseAction {
    pub kind: PointerKind,
    pub modifiers: KeyModifiers,
    /// The press's click count (1: a single click, 2, 3, …): a pixel platform's own double-click
    /// interval and distance, or the terminal resolver's counts; 0 for an event that is no click,
    /// and for a left press the frontend doesn't count yet (the core reads it as one).
    pub click_count: u8,
    /// The touch layout's floating side panel is showing and the pointer is outside it, over
    /// the editor, the bottom panel or the terminal area (a press there hides it).
    pub outside_side: bool,
}

impl MouseAction {
    /// An action of `kind`, with `click_count` (0 for a kind that is no click, or a left press not
    /// counted yet: the core reads it as one).
    pub fn new(kind: PointerKind, click_count: u8) -> Self {
        MouseAction {
            kind,
            modifiers: KeyModifiers::NONE,
            click_count,
            outside_side: false,
        }
    }

    /// A pointer move with no button held (what every frontend's any-motion event sends).
    pub fn is_move(&self) -> bool {
        matches!(self.kind, PointerKind::Move { button: None })
    }

    pub fn shift(&self) -> bool {
        self.modifiers.contains(KeyModifiers::SHIFT)
    }

    pub fn alt(&self) -> bool {
        self.modifiers.contains(KeyModifiers::ALT)
    }

    /// Ctrl or Cmd (a terminal's mouse reports carry Ctrl, rarely Cmd).
    pub fn ctrl_or_cmd(&self) -> bool {
        self.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
    }
}

/// A cell in a view's own grid (its text area's top left is 0, 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cell2 {
    pub row: usize,
    pub col: usize,
}

/// A cell of a terminal screen, counted from its area's top left and clamped into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermPoint {
    pub col: u16,
    /// `height` for the partly shown row below a screen a pixel frontend draws partly scrolled
    /// back (the next newer line).
    pub row: u16,
    /// The area's size in cells.
    pub width: u16,
    pub height: u16,
    /// The pointer was inside the area (else `col` / `row` are its clamped edge).
    pub inside: bool,
}

/// A place in a text tab's text, from a pointer over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPoint {
    pub line: usize,
    /// The byte under the pointer (the line's end past its text).
    pub at: ByteIdx,
    /// The line-relative display column, past the line's text when the pointer is.
    pub col: DisplayCol,
    /// The pointer is in the text area (not the gutter or the margin).
    pub in_text: bool,
    /// Over a character of the row's text.
    pub over: bool,
    /// Exactly at the end of the row's text.
    pub at_end: bool,
    /// Below the last line (not wrapping).
    pub past_end: bool,
    /// The pointer's row is the first screen row of its line.
    pub first_row: bool,
    /// The pointer is in the gutter column next to the text, where line markers are drawn.
    pub marker_col: bool,
}

/// What a text or diff tab shows under the pointer besides plain text.
#[derive(Debug, Clone, PartialEq)]
pub enum Special {
    None,
    /// The code action lightbulb of this group.
    Bulb(GroupId),
    /// A merge conflict's action button and its conflict's start.
    Merge(MergeButton, ByteIdx),
    /// The inline blame's hash: the commit id.
    BlameHash(String),
}

/// A thread block's row and column in a review diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockPoint {
    /// Index into the diff tab's threads.
    pub thread: usize,
    /// The block's row under the pointer (0: its header).
    pub rel: usize,
    /// The pointer's column within the block.
    pub x: usize,
    pub width: u16,
    /// Over the header's collapse toggle.
    pub on_toggle: bool,
}

/// A cell in a diff tab's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffCell {
    /// The screen row within the rows area.
    pub row: usize,
    /// The cell's distance right of each side's text column (inline: both the one column's).
    pub dx: [u16; 2],
    /// Right of the side-by-side divider (always false inline).
    pub right_of_divider: bool,
    /// At or right of the right side's text column.
    pub in_right_text: bool,
}

/// What a diff tab's header, buttons, blocks and rows are under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffPart {
    None,
    OpenFile,
    Comment,
    OpenVersion,
    Restore,
    Block(BlockPoint),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiffPoint {
    pub part: DiffPart,
    /// A hunk's Stage / Unstage, Revert and (compare tabs) Apply button under the pointer.
    pub button: Option<usize>,
    pub revert: Option<usize>,
    pub apply: Option<(usize, bool)>,
    /// The pointer is over the rows (buttons are drawn over them).
    pub cell: Option<DiffCell>,
}

/// The hex tab's data inspector under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexPart {
    None,
    Follow(crate::hex::RowKind),
    Toggle,
    Row(crate::hex::RowKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HexPoint {
    pub part: HexPart,
    /// The offset the inspector's values were read from.
    pub offset: usize,
    /// The cell in the byte grid, when the pointer is on it.
    pub cell: Option<Cell2>,
}

/// What a group's editor area shows under the pointer, by the kind of its active tab.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewPoint {
    None,
    /// A text tab; `None` where no position maps (a row past the text area).
    Text(Option<TextPoint>),
    Diff(DiffPoint),
    Hex(HexPoint),
    /// A Markdown preview: the cell when it is on the text.
    Markdown(Option<Cell2>),
    Terminal(TermPoint),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditorHit {
    pub group: GroupId,
    pub view: ViewPoint,
    pub special: Special,
}

/// A point on a scroll bar's track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarPoint {
    pub target: ScrollTarget,
    /// The pointer's cell along the track (a row; a column for the horizontal bar).
    pub along: u16,
    /// The track's length in cells.
    pub len: u16,
    /// `None`: nothing to scroll (no thumb); else whether the pointer is on the thumb.
    pub thumb: Option<bool>,
}

/// The find widget's parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindPart {
    /// An option toggle (0 case, 1 whole word, 2 regex, 3 hex).
    Toggle(usize),
    /// An input, and the offset in its text under the pointer.
    Input(Field, usize),
    /// The widget's row of this input, elsewhere.
    Row(Field),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchPart {
    Toggle(SearchCommand),
    ReplaceAll,
    ReplaceRow(crate::search_view::RowKey),
    Dismiss(crate::search_view::RowKey),
    Chevron(std::path::PathBuf),
    Details,
    ReplaceToggle,
    /// An input and the offset in its text under the pointer.
    Input(Input, usize),
    Row(crate::search_view::RowKey),
    /// In the list below its rows, or anywhere else in the view.
    Elsewhere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPoint {
    pub part: SearchPart,
    /// The pointer's row within the results list, when it is over it, and the key drawn there.
    pub list_row: Option<usize>,
    pub row: Option<crate::search_view::RowKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScmPart {
    Refresh,
    Discard(crate::scm::RowKey),
    Button(crate::scm::RowKey, bool),
    Row(crate::scm::RowKey),
    Elsewhere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmPoint {
    pub part: ScmPart,
    /// The list row under the pointer (its buttons are drawn over it).
    pub row: Option<crate::scm::RowKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewPart {
    Switcher,
    Summary,
    Divider(crate::review::Pane),
    Button(Command),
    FilesHeader,
    ConvHeader,
    /// A CONVERSATIONS row and the list's length; `None` below the last row.
    ConvList(Option<(usize, usize)>),
    PendingHeader,
    PendingList(Option<(usize, usize)>),
    /// A files list row's path.
    File(String),
    Elsewhere,
}

/// The side panel's view-specific parts, by the view shown (`None`: not drawn yet).
#[derive(Debug, Clone, PartialEq)]
pub enum SideHit {
    /// The Explorer's blank space.
    Plain,
    Search(Option<SearchPoint>),
    Scm(Option<ScmPoint>),
    Review(Option<ReviewPart>),
    /// The Tools view's row under the pointer.
    Tools(Option<Option<crate::tools_view::RowKey>>),
}

/// The bottom panel under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelHit {
    /// The Problems / Locations list's row under the pointer.
    pub row: Option<crate::grouped::RowKey>,
    /// The shown task's terminal cell, while a task tab is shown.
    pub term: Option<TermPoint>,
}

/// A quick diff peek's parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeekPart {
    Stage,
    Close,
    Body,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PalettePart {
    /// Not drawn yet (nothing to hit).
    Undrawn,
    /// The input and the offset in its text under the pointer.
    Input(usize),
    /// The list row's index.
    Row(usize),
    /// In the box elsewhere.
    Inside,
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayPart {
    Undrawn,
    Bar(BarPoint),
    /// A row of the list (the Keyboard Shortcuts view's), by index into its rows.
    Row(usize),
    Inside,
    Outside,
}

/// Where the pointer is.
#[derive(Debug, Clone, PartialEq)]
pub enum MouseTarget {
    Icon(SidePanel),
    SideBorder,
    /// An Explorer row, by entry index (the scroll added).
    ExplorerRow(usize),
    HistoryDivider,
    FileHistoryDivider,
    FileHistoryHeader,
    /// A File History entry, by list row (the list's top added).
    FileHistoryRow(usize),
    HistoryHeader,
    /// A commit row, by list row (the list's top added).
    HistoryRow(usize),
    /// Anywhere else in the side panel, by the view shown.
    SidePanel(SideHit),
    Divider(DividerId),
    Tab(GroupId, usize),
    TabClose(GroupId, usize),
    TabBar(GroupId),
    /// A tab bar's scroll arrow: `‹` (false) or `›` (true).
    TabArrow(GroupId, bool),
    NewTab(GroupId),
    Banner(GroupId, Option<BannerAction>),
    /// The breadcrumbs row: a symbol crumb (its depth in the chain) or anywhere else on it.
    Breadcrumbs(GroupId, Option<usize>),
    /// A line sticky scroll pinned over a text editor's top (its 0-based line).
    StickyLine(GroupId, usize),
    Editor(EditorHit),
    ScrollBar(BarPoint),
    PanelBorder,
    TerminalBorder,
    PanelTab(PanelTab),
    PanelTabClose(RunId),
    Panel(PanelHit),
    Status,
    Title,
    TitleButton(usize),
    StatusProblems,
    StatusIndentation,
    StatusLanguage,
    StatusEnvironment,
    /// The hover popup; `link` is on its quick fixes row.
    Hover {
        link: bool,
    },
    /// The completion list, the row under the pointer by list index.
    Completion {
        row: Option<usize>,
    },
    CodeActions {
        row: Option<usize>,
    },
    /// The context menu, the item under the pointer.
    ContextMenu {
        item: Option<usize>,
    },
    QuickDiff(PeekPart),
    /// The find widget; events other than a left press go on to `under`.
    Find {
        part: FindPart,
        under: Box<MouseTarget>,
    },
    Palette(PalettePart),
    CheatSheet(OverlayPart),
    Keys(OverlayPart),
    Nothing,
}

impl MouseTarget {
    /// A popup drawn over the editor that takes the pointer events over it.
    pub fn is_popup(&self) -> bool {
        matches!(
            self,
            MouseTarget::Hover { .. }
                | MouseTarget::Completion { .. }
                | MouseTarget::CodeActions { .. }
                | MouseTarget::ContextMenu { .. }
                | MouseTarget::QuickDiff(_)
        )
    }
}

/// What a drag in progress needs from the pointer, resolved by the frontend for the current
/// `Drag`.
#[derive(Debug, Clone, PartialEq)]
pub enum DragPoint {
    /// No drag, or nothing to resolve (a drag whose subject is gone).
    None,
    /// The side panel's width: the pointer's column relative to the panel's left edge, plus one.
    SideWidth(u16),
    /// The side panel's width in pixels: the GUI's own unit (its panel is not measured in cells).
    SideWidthPx(u16),
    /// The pointer's row, and the terminal area's top row while it is shown (the panel ends there).
    PanelBorder {
        row: u16,
        terminal_top: Option<u16>,
    },
    /// The pointer's row, and the terminal area's bottom row (exclusive: the status bar's row, in
    /// both frontends).
    TerminalBorder {
        row: u16,
        bottom: u16,
    },
    /// A split divider: the ratio the pointer sets.
    Divider(f32),
    /// A text position in the active group (clamped into its text area).
    Text(Option<TextPoint>),
    /// A scroll bar's thumb: the pointer's cell along the track (may lie beyond it) and the
    /// track's length.
    ScrollBar {
        along: i32,
        len: u16,
    },
    Tab(Option<TabDrop>),
    /// What is under the pointer (the Explorer's drop folder).
    Target(Box<MouseTarget>),
    /// A text field's offset under the pointer.
    Field(usize),
    /// A side section's divider: the pointer's distance above the panel's bottom row and the
    /// body's height.
    SideSection {
        to_bottom: u16,
        body: u16,
    },
    /// The same for the Code Review panel's sections: the body's top and height give `to_bottom`.
    ReviewSection {
        to_bottom: u16,
        body: u16,
    },
    Hex(Cell2),
    Markdown(Cell2),
    Diff(DiffCell),
    Terminal(TermPoint),
    /// The pointer's raw cell (a touch gesture measures from where it began), its cell on a
    /// shell's screen when the press is on one, and the width of the pressed tab bar's tabs
    /// area when it is on one with scroll arrows.
    Pointer {
        at: (u16, u16),
        term: Option<TermPoint>,
        bar_width: Option<u16>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buttons() -> [(MouseButton, Button); 5] {
        [
            (MouseButton::Left, Button::Left),
            (MouseButton::Middle, Button::Middle),
            (MouseButton::Right, Button::Right),
            (MouseButton::Back, Button::Back),
            (MouseButton::Forward, Button::Forward),
        ]
    }

    #[test]
    fn every_terminal_kind_maps_to_a_pointer_kind() {
        for (raw, want) in buttons() {
            assert_eq!(PointerKind::from(MouseEventKind::Down(raw)), PointerKind::Down(want));
            assert_eq!(PointerKind::from(MouseEventKind::Up(raw)), PointerKind::Up(want));
            assert_eq!(
                PointerKind::from(MouseEventKind::Drag(raw)),
                PointerKind::Move { button: Some(want) }
            );
        }
        assert_eq!(
            PointerKind::from(MouseEventKind::Moved),
            PointerKind::Move { button: None }
        );
        let wheel = |x, y| PointerKind::Wheel { x, y };
        assert_eq!(PointerKind::from(MouseEventKind::ScrollUp), wheel(0.0, -3.0));
        assert_eq!(PointerKind::from(MouseEventKind::ScrollDown), wheel(0.0, 3.0));
        assert_eq!(PointerKind::from(MouseEventKind::ScrollLeft), wheel(-4.0, 0.0));
        assert_eq!(PointerKind::from(MouseEventKind::ScrollRight), wheel(4.0, 0.0));
    }

    #[test]
    fn pointer_kinds_map_back_for_the_terminal_protocol() {
        let mut kinds: Vec<MouseEventKind> = Vec::new();
        for (raw, _) in buttons() {
            kinds.extend([
                MouseEventKind::Down(raw),
                MouseEventKind::Up(raw),
                MouseEventKind::Drag(raw),
            ]);
        }
        kinds.extend([
            MouseEventKind::Moved,
            MouseEventKind::ScrollUp,
            MouseEventKind::ScrollDown,
            MouseEventKind::ScrollLeft,
            MouseEventKind::ScrollRight,
        ]);
        for kind in kinds {
            assert_eq!(MouseEventKind::from(PointerKind::from(kind)), kind);
        }
        // A wheel's magnitude is not in the terminal protocol: its direction survives.
        let up = PointerKind::Wheel { x: 0.0, y: -1.5 };
        assert_eq!(MouseEventKind::from(up), MouseEventKind::ScrollUp);
    }

    #[test]
    fn the_constructor_carries_the_kind_and_the_count() {
        let a = MouseAction::new(PointerKind::Down(Button::Left), 2);
        assert_eq!(a.kind, PointerKind::Down(Button::Left));
        assert_eq!(a.click_count, 2);
        assert_eq!(a.modifiers, KeyModifiers::NONE);
        assert!(!a.outside_side);
    }
}
