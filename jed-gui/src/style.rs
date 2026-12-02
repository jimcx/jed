//! The native chrome's sizes: the one table the tab bars, dividers and drop zones read, so the
//! look is tuned in one place. Colours still come from the theme's keys.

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
/// A tab bar's thin scroll bar at its bottom edge.
pub const TAB_SCROLLBAR: f32 = 2.0;
pub const TAB_SCROLLBAR_INSET: f32 = 2.0;
/// How far one wheel line scrolls the tab strip, and the step the reveal leaves.
pub const TAB_WHEEL_STEP: f32 = 40.0;
/// The split divider's line and its centred grab band (VS Code's sash).
pub const SASH_WIDTH: f32 = 1.0;
pub const SASH_GRAB: f32 = 4.0;
/// The smallest a group is laid out to in pixels (both a tab bar and some content).
pub const MIN_GROUP_W: f32 = 90.0;
pub const MIN_GROUP_H: f32 = 60.0;
/// How far a tab press moves before it becomes a drag (gui_native_chrome-c).
pub const DRAG_THRESHOLD: f32 = 4.0;
/// A drop overlay's animation between zones (gui_native_chrome-c). Reserved: the overlay does
/// not animate yet (see docs/dev/gui.md).
#[allow(dead_code)]
pub const DROP_ANIM_MS: u64 = 150;

/// An overlay or popup box's UI row, padding, border and corner.
pub const UI_ROW_H: f32 = 22.0;
pub const BOX_PAD: f32 = 8.0;
pub const BOX_BORDER: f32 = 1.0;
pub const BOX_RADIUS: f32 = 4.0;
/// The palette's width and its distance from the window's top.
pub const PALETTE_W: f32 = 560.0;
pub const PALETTE_TOP: f32 = 28.0;
/// The find widget's distance from the content's top and its width.
pub const FIND_TOP: f32 = 4.0;
pub const FIND_W: f32 = 380.0;
/// The hover wraps to this width at most.
pub const HOVER_MAX_W: f32 = 480.0;
/// The editor popups' widths.
pub const POPUP_MAX_W: f32 = 420.0;
pub const PEEK_MAX_W: f32 = 720.0;
/// The dialog box's width.
pub const DIALOG_MIN_W: f32 = 360.0;
pub const DIALOG_MAX_W: f32 = 640.0;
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
