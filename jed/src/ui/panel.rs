//! The bottom panel, painted from `panel_rows`' neutral rows (the same model jed-gui draws):
//! `render` asks `App::panel_view` for the panel's rows and hit data and puts them in the
//! ratatui buffer — the tab strip (PROBLEMS / LOCATIONS with badges, a tab per task run with its
//! state mark and `×`), the Problems / Locations lists, or a task tab's frame, whose terminal
//! (`ui::task::paint_term`) is drawn over the frame's fill. The border row is `borders`'s.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::App;

/// What the panel drew for the hit map.
#[derive(Default)]
pub struct PanelHits {
    pub tabs: Vec<(Rect, crate::layout::PanelTab)>,
    /// Task tabs' close buttons.
    pub closes: Vec<(Rect, crate::tasks::RunId)>,
    /// The shown list (Problems or Locations).
    pub list: Option<crate::layout::ListHit>,
    /// Its scroll bar (the list's last column).
    pub scrollbar: Option<(crate::layout::ScrollTarget, crate::layout::ScrollBarHit)>,
}

/// Draws the panel in `area` (its top row is the border); returns its tab labels, the task
/// tabs' close buttons and the shown list's hits.
pub fn render(f: &mut Frame, area: Rect, app: &mut App) -> PanelHits {
    let Some(view) = app.panel_view(area.into()) else {
        return PanelHits::default();
    };
    let truecolor = app.theme.truecolor();
    let out = f.buffer_mut();
    out.set_style(area, view.base.to_ratatui(truecolor));
    for (i, row) in view.rows.iter().enumerate() {
        let y = area.y + i as u16;
        for run in row {
            let x = area.x + run.col as u16;
            let room = area.right().saturating_sub(x) as usize;
            out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
        }
    }
    if let Some(term) = &view.term {
        super::task::paint_term(f, term, truecolor);
    }
    PanelHits {
        tabs: view.tabs.into_iter().map(|(r, t)| (r.into(), t)).collect(),
        closes: view.closes.into_iter().map(|(r, id)| (r.into(), id)).collect(),
        list: view.list,
        scrollbar: view.scrollbar.map(|(t, b)| (t, b.into())),
    }
}
