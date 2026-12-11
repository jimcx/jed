//! The splash screen's layout, what an editor group with no tabs shows: the "Jed" logo (a large J,
//! then a smaller "ed" by its top) with "Jim's Editor" under the "ed", centred, and the version
//! (`build.rs`) centred under that. `items` says what goes where (in cells from the area's top
//! left, each with a theme key); `ui/splash.rs` paints it into ratatui and jed-gui into gpui.

use unicode_width::UnicodeWidthStr;

pub const LOGO: [&str; 7] = [
    "███████▄                 ███",
    "     ███  ▄██▀▀██▄  ▄██▀▀███",
    "     ███  ███▀▀▀▀▀  ███  ███",
    "     ███  ▀██▄▄▄█▀  ▀██▄▄███",
    "     ███",
    "██▄  ███",
    " ▀█████▀",
];

/// Where the "ed" starts in the logo's rows, and how wide it is: the subtitle is centred under it.
pub const ED_COL: u16 = 10;
pub const ED_WIDTH: u16 = 18;
/// The logo row the subtitle goes on (a blank row below the "ed").
pub const SUBTITLE_ROW: u16 = 5;

pub const SUBTITLE: &str = "Jim's Editor";

/// One piece of the splash: `text` at cell (`x`, `y`) in `key`'s style patched on the editor's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub x: u16,
    pub y: u16,
    pub text: String,
    pub key: &'static str,
}

/// `version` fitted to `width` columns: as is, or cut with `…`.
pub fn fit(version: &str, width: usize) -> String {
    if version.width() <= width {
        return version.to_string();
    }
    let mut out = String::new();
    for ch in version.chars() {
        if out.width() + ch.to_string().width() + 1 > width {
            break;
        }
        out.push(ch);
    }
    out + "…"
}

/// The splash in an area of `width` x `height` cells: the logo with the subtitle under its "ed"
/// when it fits, else just the subtitle, else nothing.
pub fn items(width: u16, height: u16) -> Vec<Item> {
    let logo_width = LOGO.iter().map(|l| l.width()).max().unwrap_or(0) as u16;
    let logo_height = LOGO.len() as u16;
    let sub_width = SUBTITLE.width() as u16;
    let mut out = Vec::new();
    let item = |x, y, text: &str, key| Item {
        x,
        y,
        text: text.to_string(),
        key,
    };
    if width >= logo_width + 2 && height >= logo_height + 2 {
        let x = (width - logo_width) / 2;
        let top = (height - logo_height) / 2;
        for (i, line) in LOGO.iter().enumerate() {
            out.push(item(x, top + i as u16, line, "splash.logo"));
        }
        out.push(item(
            x + ED_COL + (ED_WIDTH - sub_width) / 2,
            top + SUBTITLE_ROW,
            SUBTITLE,
            "splash.subtitle",
        ));
        let version = fit(env!("JED_VERSION"), ED_WIDTH as usize);
        let pad = (ED_WIDTH - version.width() as u16) / 2;
        out.push(item(
            x + ED_COL + pad,
            top + SUBTITLE_ROW + 1,
            &version,
            "splash.subtitle",
        ));
    } else if width >= sub_width && height > 0 {
        out.push(item((width - sub_width) / 2, height / 2, SUBTITLE, "splash.subtitle"));
    }
    out
}

/// `LOGO` as pixels (each cell is its upper and lower half): `[row][col]` is lit.
#[cfg(test)]
fn lit_pixels() -> Vec<Vec<bool>> {
    let width = LOGO.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let mut grid = vec![vec![false; width]; LOGO.len() * 2];
    for (row, line) in LOGO.iter().enumerate() {
        for (col, c) in line.chars().enumerate() {
            grid[row * 2][col] = matches!(c, '█' | '▀');
            grid[row * 2 + 1][col] = matches!(c, '█' | '▄');
        }
    }
    grid
}

#[cfg(test)]
mod icns;

#[cfg(test)]
mod tests {
    use super::*;

    /// The app icon drawn from `LOGO`: each cell is two square pixels (its upper and lower
    /// halves), in Dark+'s `splash.logo` colour on its editor background, in a rounded square.
    fn icon_svg() -> String {
        const SIZE: usize = 512;
        const PX: usize = 14;
        let grid = lit_pixels();
        let (width, height) = (grid[0].len(), grid.len());
        let left = (SIZE - width * PX) / 2;
        let top = (SIZE - height * PX) / 2;
        let mut rects = String::new();
        for (y, lit) in grid.iter().enumerate() {
            let mut col = 0;
            while col < lit.len() {
                if !lit[col] {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < lit.len() && lit[col] {
                    col += 1;
                }
                rects.push_str(&format!(
                    "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{PX}\"/>\n",
                    left + start * PX,
                    top + y * PX,
                    (col - start) * PX,
                ));
            }
        }
        let theme = crate::theme::Theme::dark_plus(true);
        let hex = |color: Option<_>| {
            let (r, g, b) = color.and_then(jtui::theme::rgb_of).expect("an RGB colour");
            format!("#{r:02X}{g:02X}{b:02X}")
        };
        let bg = hex(theme.get("editor").bg);
        let fg = hex(theme.get("splash.logo").fg);
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SIZE}\" height=\"{SIZE}\" \
             viewBox=\"0 0 {SIZE} {SIZE}\">\n  <!-- Generated from jed/src/splash.rs's LOGO by \
             its icon_matches_logo test. -->\n  <rect width=\"{SIZE}\" height=\"{SIZE}\" \
             rx=\"96\" fill=\"{bg}\"/>\n  <g fill=\"{fg}\" \
             shape-rendering=\"crispEdges\">\n{rects}  </g>\n</svg>\n"
        )
    }

    /// `assets/jed.svg` is the logo's pixels; `JED_WRITE_ICON=1` rewrites it after a logo change.
    #[test]
    fn icon_matches_logo() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/jed.svg");
        let svg = icon_svg();
        if std::env::var_os("JED_WRITE_ICON").is_some() {
            std::fs::write(path, &svg).unwrap();
        }
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            on_disk == svg,
            "assets/jed.svg is out of date: run JED_WRITE_ICON=1 scripts/check test icon_matches_logo"
        );
    }

    /// docs/dev/modules.md's `splash.rs` line says the icon is generated and how to regenerate it.
    #[test]
    fn modules_doc_explains_icon_generation() {
        let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/dev/modules.md")).unwrap();
        let line = doc
            .lines()
            .find(|l| l.starts_with("- `splash.rs`"))
            .expect("splash.rs line");
        assert!(
            line.contains("assets/jed.svg") && line.contains("assets/jed.icns") && line.contains("JED_WRITE_ICON=1"),
            "modules.md's splash.rs line must mention assets/jed.svg, assets/jed.icns and JED_WRITE_ICON=1"
        );
    }
}
