//! The tab tooltip (`app.tab_tip.shown`): one line, the file's path, under its tab (the hover
//! popup's colours, `editorHoverWidget.*`), moved left to stay inside the screen and cut at its
//! edge (`popup_place::tip_rect`; jed-gui places its own from the tab's pixels).

use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use crate::app::App;
use crate::layout::GroupHit;
use crate::popup_place::tip_rect;

pub fn render(f: &mut Frame, app: &App, groups: &[GroupHit]) {
    let Some(shown) = &app.tab_tip.shown else { return };
    let Some(g) = groups.iter().find(|g| g.id == shown.group) else {
        return;
    };
    let Some(tab) = g.tabs.iter().find(|t| t.index == shown.index) else {
        return;
    };
    let touch_bottom = app.touch() && app.settings.tabs_at_bottom;
    let Some(rect) = tip_rect(f.area(), g.tab_bar, tab.x0, shown.text.width(), touch_bottom) else {
        return;
    };
    let theme = &app.theme;
    let style = theme
        .get("editorHoverWidget.background")
        .patch(theme.get("editorHoverWidget.foreground"));
    let out = f.buffer_mut();
    out.set_style(rect, style);
    let line = format!(" {} ", shown.text);
    out.set_stringn(
        rect.x,
        rect.y,
        format!("{line:<w$}", w = rect.width as usize),
        rect.width as usize,
        style,
    );
}
