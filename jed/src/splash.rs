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
