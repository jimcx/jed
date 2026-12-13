//! An image tab (`image_tab::ImageTab`) in the terminal as half blocks: each cell is `▀` with the
//! upper pixel as its foreground and the lower as its background, so a view of `cols × rows`
//! cells shows `cols × 2·rows` square-ish pixels. The frame is box-filtered down (nearest when
//! zoomed in) into a raster the size of the view, cached on the tab while the frame, view size,
//! scale and pan stay the same; transparent pixels are laid over a checkerboard of the
//! `image.checker*` theme keys. The pixels' own colours come from `theme::pixel`.

use ratatui::Frame;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use super::kitty::{self, Graphics};
use crate::image_tab::{ImageTab, Raster, State};
use crate::theme::{self, Theme};
use jtui::style::Rgb;

/// The checkerboard's squares, in screen pixels.
const CHECKER: u32 = 4;

/// Scales the picture to a `pw × ph` view at the tab's scale and pan (cached on the tab).
pub fn raster(tab: &mut ImageTab, pw: u32, ph: u32) -> &Raster {
    let (key, scale) = raster_key(tab, pw, ph);
    if tab.raster.as_ref().is_none_or(|r| r.key != key) {
        let r = build(tab.frame.as_deref(), tab.pan, key, pw, ph, scale);
        tab.raster = Some(r);
    }
    tab.raster.as_ref().expect("just set")
}

/// What a raster of `tab` at `pw × ph` depends on (frame, view size, scale, pan), and the scale.
pub fn raster_key(tab: &ImageTab, pw: u32, ph: u32) -> ([u64; 6], f32) {
    let scale = tab.scale();
    let key = [
        tab.frame_gen,
        u64::from(pw),
        u64::from(ph),
        u64::from(scale.to_bits()),
        u64::from(tab.pan.0.to_bits()),
        u64::from(tab.pan.1.to_bits()),
    ];
    (key, scale)
}

/// For each screen pixel `0..n` along an axis, the source pixels it covers (`lo..hi`), for the
/// screen pixels the picture covers (`first..last`).
struct Axis {
    first: u32,
    last: u32,
    ranges: Vec<(u32, u32)>,
}

fn axis(view: u32, img: u32, scale: f32, pan: f32) -> Axis {
    let centre = img as f32 / 2.0 + pan;
    // The picture's first screen pixel, whole so its edges fall between pixels.
    let origin = (view as f32 / 2.0 - centre * scale).round();
    let first = origin.max(0.0) as u32;
    let last = ((origin + img as f32 * scale).round().max(0.0) as u32).min(view);
    let mut ranges = Vec::with_capacity(last.saturating_sub(first) as usize);
    for s in first..last {
        let (a, b) = if scale >= 1.0 {
            // Zoomed in: the pixel under the screen pixel's centre.
            let c = (s as f32 + 0.5 - origin) / scale;
            (c, c)
        } else {
            ((s as f32 - origin) / scale, (s as f32 + 1.0 - origin) / scale)
        };
        let lo = (a.floor().max(0.0) as u32).min(img - 1);
        let hi = (b.ceil().max(0.0) as u32).clamp(lo + 1, img);
        ranges.push((lo, hi));
    }
    Axis { first, last, ranges }
}

/// Scales `frame` into a `pw × ph` raster. Blocking: the kitty path runs it in `spawn_blocking`.
pub fn build(frame: Option<&image::RgbaImage>, pan: (f32, f32), key: [u64; 6], pw: u32, ph: u32, scale: f32) -> Raster {
    let mut r = Raster {
        key,
        width: pw,
        height: ph,
        rect: [0; 4],
        pixels: vec![[0; 4]; (pw * ph) as usize],
    };
    let Some(frame) = frame else { return r };
    let (w, h) = frame.dimensions();
    if w == 0 || h == 0 || pw == 0 || ph == 0 {
        return r;
    }
    let xs = axis(pw, w, scale, pan.0);
    let ys = axis(ph, h, scale, pan.1);
    r.rect = [xs.first, ys.first, xs.last, ys.last];
    let raw = frame.as_raw();
    for (dy, &(y0, y1)) in ys.ranges.iter().enumerate() {
        let sy = ys.first + dy as u32;
        for (dx, &(x0, x1)) in xs.ranges.iter().enumerate() {
            let sx = xs.first + dx as u32;
            // Premultiplied sums: a transparent pixel's colour doesn't tint its neighbours.
            let (mut sr, mut sg, mut sb, mut sa) = (0u64, 0u64, 0u64, 0u64);
            for y in y0..y1 {
                let row = (y * w) as usize * 4;
                for p in raw[row + x0 as usize * 4..row + x1 as usize * 4].as_chunks::<4>().0 {
                    let a = u64::from(p[3]);
                    sr += u64::from(p[0]) * a;
                    sg += u64::from(p[1]) * a;
                    sb += u64::from(p[2]) * a;
                    sa += a;
                }
            }
            let n = u64::from((y1 - y0) * (x1 - x0));
            // (No coverage at all: every sum is 0 too.)
            let d = sa.max(1);
            r.pixels[(sy * pw + sx) as usize] = [(sr / d) as u8, (sg / d) as u8, (sb / d) as u8, (sa / n) as u8];
        }
    }
    r
}

/// The checkerboard's two greys (`image.checkerLight` / `image.checkerDark`).
pub fn checker_colours(theme: &Theme) -> [Rgb; 2] {
    [
        theme.neutral("image.checkerLight").bg.unwrap_or(Rgb(0x3C, 0x3C, 0x3C)),
        theme.neutral("image.checkerDark").bg.unwrap_or(Rgb(0x2B, 0x2B, 0x2B)),
    ]
}

/// The view's background beside the picture: the editor's.
pub fn outside_colour(theme: &Theme) -> Rgb {
    theme.neutral("editor").bg.unwrap_or(Rgb(0x1E, 0x1E, 0x1E))
}

/// The colour of screen pixel (`x`, `y`) of `r`: the picture's over the checkerboard, or
/// `outside` where the picture isn't.
pub fn pixel_at(r: &Raster, x: u32, y: u32, checker: [Rgb; 2], outside: Rgb) -> Rgb {
    let [x0, y0, x1, y1] = r.rect;
    if x < x0 || x >= x1 || y < y0 || y >= y1 {
        return outside;
    }
    let p = r.pixels[(y * r.width + x) as usize];
    let back = checker[((x / CHECKER + y / CHECKER) % 2) as usize];
    let a = u32::from(p[3]);
    let mix = |c: u8, b: u8| ((u32::from(c) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
    Rgb(mix(p[0], back.0), mix(p[1], back.1), mix(p[2], back.2))
}

/// Draws `tab` in `area`; sets the tab's view size first (fit and pan clamping read it). With
/// `graphics` on the picture is the terminal's own (`kitty`), else half blocks.
pub fn render(f: &mut Frame, area: Rect, tab: &mut ImageTab, theme: &Theme, graphics: &mut Graphics) {
    let base = theme.get("editor");
    f.buffer_mut().set_style(area, base);
    if area.width == 0 || area.height == 0 {
        return;
    }
    let (pw, ph) = if graphics.enabled {
        let (cols, rows) = (area.width.min(kitty::MAX_CELLS), area.height.min(kitty::MAX_CELLS));
        (u32::from(cols) * graphics.cell.0, u32::from(rows) * graphics.cell.1)
    } else {
        (u32::from(area.width), u32::from(area.height) * 2)
    };
    tab.set_viewport(pw, ph);
    if graphics.enabled {
        tab.set_cell(graphics.cell.0, graphics.cell.1);
    } else {
        tab.set_cell(1, 2);
    }
    let message = match &tab.state {
        State::Ready => None,
        _ => Some(tab.status()),
    };
    if let Some(text) = message {
        let w = text.width().min(area.width as usize);
        let x = area.x + ((area.width as usize - w) / 2) as u16;
        f.buffer_mut().set_stringn(x, area.y + area.height / 2, &text, w, base);
        return;
    }
    if graphics.enabled {
        return kitty::draw(f, area, tab, theme, graphics, (pw, ph));
    }
    let truecolor = theme.truecolor();
    let (checker, outside) = (checker_colours(theme), outside_colour(theme));
    let r = raster(tab, pw, ph);
    let out = f.buffer_mut();
    for row in 0..u32::from(area.height) {
        for col in 0..pw {
            let up = pixel_at(r, col, row * 2, checker, outside);
            let down = pixel_at(r, col, row * 2 + 1, checker, outside);
            if up == outside && down == outside {
                continue;
            }
            let cell = &mut out[(area.x + col as u16, area.y + row as u16)];
            cell.set_symbol("▀");
            cell.set_fg(theme::pixel(up.0, up.1, up.2, truecolor));
            cell.set_bg(theme::pixel(down.0, down.1, down.2, truecolor));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_tab::Zoom;
    use image::RgbaImage;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn tab(img: RgbaImage, view: (u32, u32)) -> ImageTab {
        let mut t = ImageTab::loading(PathBuf::from("a.png"), Zoom::Fit);
        t.state = State::Ready;
        t.frame = Some(Arc::new(img));
        t.viewport = view;
        t
    }

    const CHECKER_PAIR: [Rgb; 2] = [Rgb(60, 60, 60), Rgb(40, 40, 40)];
    const OUT: Rgb = Rgb(30, 30, 30);

    #[test]
    fn a_2x2_image_in_one_cell_averages_each_half() {
        // Two rows of red and blue over two of black and white, in a 1 × 2 pixel view (one cell).
        let mut img = RgbaImage::new(2, 4);
        for y in 0..2 {
            img.put_pixel(0, y, image::Rgba([255, 0, 0, 255]));
            img.put_pixel(1, y, image::Rgba([0, 0, 255, 255]));
            img.put_pixel(0, y + 2, image::Rgba([0, 0, 0, 255]));
            img.put_pixel(1, y + 2, image::Rgba([255, 255, 255, 255]));
        }
        let mut t = tab(img, (1, 2));
        let r = raster(&mut t, 1, 2).clone();
        assert_eq!(pixel_at(&r, 0, 0, CHECKER_PAIR, OUT), Rgb(127, 0, 127));
        assert_eq!(pixel_at(&r, 0, 1, CHECKER_PAIR, OUT), Rgb(127, 127, 127));
    }

    #[test]
    fn transparency_shows_the_checkerboard_and_half_alpha_blends() {
        let mut img = RgbaImage::new(1, 1);
        img.put_pixel(0, 0, image::Rgba([255, 255, 255, 0]));
        let mut t = tab(img, (8, 8));
        t.set_scale(4.0);
        let r = raster(&mut t, 8, 8).clone();
        assert_eq!(pixel_at(&r, 2, 2, CHECKER_PAIR, OUT), CHECKER_PAIR[0]);
        assert_eq!(pixel_at(&r, 4, 2, CHECKER_PAIR, OUT), CHECKER_PAIR[1]);
        let mut half = RgbaImage::new(1, 1);
        half.put_pixel(0, 0, image::Rgba([200, 200, 200, 128]));
        let mut t = tab(half, (8, 8));
        t.set_scale(4.0);
        let r = raster(&mut t, 8, 8).clone();
        let p = pixel_at(&r, 2, 2, CHECKER_PAIR, OUT);
        assert!(p.0 > 100 && p.0 < 140, "{p:?}");
    }

    #[test]
    fn the_picture_is_centred_and_the_rest_is_background() {
        let mut img = RgbaImage::new(2, 2);
        for p in img.pixels_mut() {
            *p = image::Rgba([9, 9, 9, 255]);
        }
        let mut t = tab(img, (6, 6));
        let r = raster(&mut t, 6, 6).clone();
        assert_eq!(r.rect, [2, 2, 4, 4]);
        assert_eq!(pixel_at(&r, 0, 0, CHECKER_PAIR, OUT), OUT);
        assert_eq!(pixel_at(&r, 2, 2, CHECKER_PAIR, OUT), Rgb(9, 9, 9));
    }
}
