//! Tab bar: one tab per open editor; `●` marks unsaved changes, `×` closes; a file deleted on
//! disk is struck through, with "(deleted)" after its name (VS Code). Tabs wider than the bar
//! scroll: `‹` / `›` at the bar's ends (dimmed when there's nothing more that way) and the wheel
//! move it a tab at a time, a touch swipe by columns (`Group::shift`, the first tab drawn cut at
//! the left); it jumps back to the active tab only when the active tab changes.
//! While a tab is dragged, `drop` marks the gap it would land in (`tab.dropMarker`). With two or
//! more groups, each bar's top-right corner shows the group's number (`tab.groupNumber`), which
//! takes the bar's last cells: the `›` arrow then sits one cell left of it. A shell tab's last
//! glyph (`●` running / `○` idle) is drawn in its state colour.
//!
//! `TabMetrics` (`App::tab_metrics`) sets the bar's rows and padding: the touch layout is three
//! rows with `  name  ×  `, the label, `×`, arrows and group number on the middle row (the other
//! rows filled with the tab's background), three-cell close and arrow targets, a `+` (new tab) at
//! the bar's right end, the drop marker across all rows and a lifted tab in `tab.lifted`.
//!
//! The layout is `crate::tab_bar::tab_bar` (shared with jed-gui); this paints its operations.

use jtui::tabs::TabMetrics;
use ratatui::Frame;
use ratatui::layout::Rect;

use crate::buffer::Buffers;
use crate::group::Group;
use crate::tab_bar::{Op, tab_bar};
use crate::theme::Theme;

pub use crate::tab_bar::{TERMINAL_KEYS, TabBarHit, max_offset, widths};

/// Draws `group`'s bar in `area` and returns what it drew (see `tab_bar::tab_bar` for the
/// arguments).
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    group: &mut Group,
    buffers: &Buffers,
    theme: &Theme,
    active_group: bool,
    drop: Option<usize>,
    number: Option<String>,
    metrics: &TabMetrics,
    lifted: Option<usize>,
) -> TabBarHit {
    // A group squeezed out of a tiny window can lie outside the frame.
    let area = area.intersection(f.area());
    let bar = tab_bar(area, group, buffers, active_group, drop, number, metrics, lifted);
    let out = f.buffer_mut();
    for op in &bar.ops {
        match op {
            Op::Fill { rect, style } => out.set_style(*rect, style.ratatui(theme)),
            Op::Text { x, y, text, max, style } => {
                out.set_stringn(*x, *y, text, usize::from(*max), style.ratatui(theme));
            }
        }
    }
    bar.hit
}
