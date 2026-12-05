//! The native chrome's sizes: the one table the tab bars, dividers, drop zones, overlays,
//! dialogs, find widget and popups read, so the look is tuned in one place. Colours still come
//! from the theme's keys.

/// The tab bar's height.
pub const TAB_HEIGHT: f32 = 35.0;
/// Padding left and right inside a tab.
pub const TAB_PAD: f32 = 10.0;
/// The kind icon's box and the gap after it.
pub const TAB_ICON: f32 = 16.0;
pub const TAB_GAP: f32 = 6.0;
/// The close button's box.
pub const TAB_CLOSE: f32 = 20.0;
/// A tab's bounds before its label is clipped.
pub const TAB_MIN_WIDTH: f32 = 60.0;
pub const TAB_MAX_WIDTH: f32 = 240.0;
/// The 1 px line between tabs.
pub const TAB_SEPARATOR: f32 = 1.0;
/// A tab bar's thin scroll bar at its bottom edge (shown on hover), its inset from that edge and
/// its thumb's smallest width.
pub const TAB_SCROLLBAR: f32 = 2.0;
pub const TAB_SCROLLBAR_INSET: f32 = 2.0;
pub const TAB_SCROLLBAR_MIN_THUMB: f32 = 20.0;
/// How far one wheel line scrolls the tab strip.
pub const TAB_WHEEL_STEP: f32 = 40.0;
/// The least room left for a tab's description before it is dropped rather than clipped.
pub const TAB_DESC_MIN: f32 = 12.0;
/// The group number's inset from its bar's right end.
pub const TAB_NUMBER_PAD: f32 = 6.0;
/// A tab tooltip's padding left and right.
pub const TAB_TIP_PAD: f32 = 6.0;
/// The chrome's UI text line height, as a multiple of the UI font size.
pub const UI_LINE_HEIGHT: f32 = 1.2;
/// A tab drag's insertion line: its width and its inset from the bar's top and bottom.
pub const DROP_MARKER_W: f32 = 2.0;
pub const DROP_MARKER_INSET: f32 = 2.0;
/// The opacity of a drop zone's `editorGroup.dropBackground` shade and of the dragged tab's copy.
pub const DROP_SHADE_ALPHA: f32 = 0.4;
pub const DRAG_COPY_ALPHA: f32 = 0.6;
/// The split divider's line and its centred grab band (VS Code's sash).
pub const SASH_WIDTH: f32 = 1.0;
pub const SASH_GRAB: f32 = 4.0;
/// The smallest a group is laid out to in pixels (both a tab bar and some content).
pub const MIN_GROUP_W: f32 = 90.0;
pub const MIN_GROUP_H: f32 = 60.0;
/// How far a tab press moves before it becomes a drag (gui_native_chrome-c).
pub const DRAG_THRESHOLD: f32 = 4.0;
/// How long a drop overlay takes to ease from one zone to the next (VS Code's ~150 ms).
pub const DROP_ANIM_MS: u64 = 150;
/// How long a scroll a command causes takes to ease to its target.
pub const SCROLL_ANIM_MS: u64 = 120;
/// Scrolls of at most this many rows (typing, a cursor move) jump instead of animating.
pub const SCROLL_ANIM_MIN_ROWS: f64 = 2.0;

/// An overlay or popup box's UI row, padding, border and corner.
pub const UI_ROW_H: f32 = 22.0;
pub const BOX_PAD: f32 = 8.0;
pub const BOX_BORDER: f32 = 1.0;
pub const BOX_RADIUS: f32 = 4.0;
/// A row's inner padding left and right, and its corner, inside a box (a list row, an input).
pub const ROW_PAD: f32 = 4.0;
pub const ROW_RADIUS: f32 = 2.0;
/// The gap between a box's rows: the palette, find widget and hover; the popup lists.
pub const BOX_ROW_GAP: f32 = 2.0;
pub const LIST_ROW_GAP: f32 = 1.0;
/// The gap between a popup row's pieces (mark, label, detail; a peek's title and buttons) and a
/// small button's or tooltip's padding left and right.
pub const PIECE_GAP: f32 = 6.0;
pub const BUTTON_PAD: f32 = 6.0;
/// The palette's width and its distance from the window's top, and the room it keeps from the
/// window's sides and bottom.
pub const PALETTE_W: f32 = 560.0;
pub const PALETTE_TOP: f32 = 28.0;
pub const PALETTE_MARGIN: f32 = 16.0;
/// The gap before a palette row's key binding.
pub const PALETTE_KEYS_GAP: f32 = 8.0;
/// The cheat sheet's widest box, one column's width and the gap between columns, and the gap
/// between a line's key and its title.
pub const CHEAT_W: f32 = 720.0;
pub const CHEAT_COL_W: f32 = 240.0;
pub const CHEAT_COL_GAP: f32 = 16.0;
pub const CHEAT_KEY_GAP: f32 = 8.0;
/// The Keyboard Shortcuts view's key, context and source columns and the gap between columns.
pub const KEYS_KEY_W: f32 = 140.0;
pub const KEYS_CONTEXT_W: f32 = 140.0;
pub const KEYS_SOURCE_W: f32 = 120.0;
pub const KEYS_COL_GAP: f32 = 10.0;
/// An overlay's scroll bar track's width (the list keeps clear of it by a little more).
pub const OVERLAY_BAR_W: f32 = 10.0;
pub const OVERLAY_LIST_PR: f32 = 12.0;
/// The find widget's distance from the content's top, its width, the room it keeps from the
/// content's left edge, its narrowest, a toggle's width, the gap between the first row's pieces
/// and the count's narrowest.
pub const FIND_TOP: f32 = 4.0;
pub const FIND_W: f32 = 380.0;
pub const FIND_EDGE: f32 = 8.0;
pub const FIND_MIN_W: f32 = 120.0;
pub const FIND_TOGGLE_W: f32 = 22.0;
pub const FIND_PIECE_GAP: f32 = 4.0;
pub const FIND_COUNT_MIN_W: f32 = 60.0;
/// The hover wraps to this width at most.
pub const HOVER_MAX_W: f32 = 480.0;
/// The editor popups' widths, the room they keep from the group's sides, and the narrowest a
/// hover / peek and a list get.
pub const POPUP_MAX_W: f32 = 420.0;
pub const PEEK_MAX_W: f32 = 720.0;
pub const POPUP_EDGE: f32 = 16.0;
pub const POPUP_MIN_W: f32 = 160.0;
pub const LIST_MIN_W: f32 = 120.0;
/// The dialog box's width, and the room it keeps from the window's edges.
pub const DIALOG_MIN_W: f32 = 360.0;
pub const DIALOG_MAX_W: f32 = 640.0;
pub const DIALOG_MARGIN: f32 = 32.0;
/// The side panel's smallest width, and the editor room kept right of it (the GUI keeps its
/// panel width in pixels, see `side.rs`; the TUI's `MIN_SIDE_WIDTH` / `MIN_EDITOR_WIDTH` stay
/// cells).
pub const SIDE_MIN_W: f32 = 170.0;
pub const SIDE_MIN_EDITOR_W: f32 = 220.0;

/// The glyph shown before a tab's label for what it shows.
pub fn kind_glyph(kind: jed::gui::TabKind) -> &'static str {
    use jed::gui::TabKind;
    match kind {
        TabKind::Text => "T",
        TabKind::Diff => "±",
        TabKind::Hex => "#",
        TabKind::Markdown => "M",
        TabKind::Shell => ">",
    }
}
