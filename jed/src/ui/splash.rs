//! The splash screen: what an editor group with no tabs shows. The layout (`crate::splash::items`)
//! is shared with jed-gui; this paints it.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::splash::items;
use crate::theme::Theme;

/// Draws the splash in `area` (the editor area, already filled with `editor`): the logo with the
/// subtitle under its "ed" when it fits, else just the subtitle, else nothing.
pub fn render(f: &mut Frame, area: Rect, theme: &Theme) {
    let base = theme.get("editor");
    let out = f.buffer_mut();
    for item in items(area.width, area.height) {
        out.set_string(
            area.x + item.x,
            area.y + item.y,
            &item.text,
            base.patch(theme.get(item.key)),
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::splash::{ED_COL, ED_WIDTH, LOGO, SUBTITLE, SUBTITLE_ROW, fit};
    use unicode_width::UnicodeWidthStr;

    fn draw(w: u16, h: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| render(f, f.area(), &Theme::dark_plus(true))).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn logo_centred_with_the_subtitle_under_the_ed() {
        let rows = draw(40, 13);
        // 7 rows in 13: three above; 6 columns left; the subtitle 3 in from the "ed".
        assert_eq!(rows[3], format!("      {}", LOGO[0]));
        assert!(rows[4 + SUBTITLE_ROW as usize].contains(&fit(env!("JED_VERSION"), ED_WIDTH as usize)));
        let row = &rows[3 + SUBTITLE_ROW as usize];
        let at = row.find(SUBTITLE).expect("subtitle drawn");
        let col = row[..at].chars().count();
        assert_eq!(col, 6 + ED_COL as usize + 3);
    }

    #[test]
    fn long_versions_are_cut_to_the_ed() {
        assert_eq!(fit("v1.2.0", 18), "v1.2.0");
        assert_eq!(fit("a-long-branch (8d91187)", 18), "a-long-branch (8d…");
        assert_eq!(fit("a-long-branch (8d91187)", 18).width(), 18);
    }

    #[test]
    fn subtitle_only_when_the_logo_does_not_fit() {
        let rows = draw(20, 3);
        assert_eq!(rows[1].trim(), SUBTITLE);
        assert!(draw(10, 3).iter().all(|r| r.is_empty()));
    }
}
