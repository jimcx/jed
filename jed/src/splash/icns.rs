//! `assets/jed.icns`, the macOS app icon, generated from `LOGO` (test-only: nothing at run time
//! needs it). The macOS icon grid: a rounded square of 824/1024 of the canvas, centred, with a
//! ~185/1024 corner radius, Dark+'s editor background and `splash.logo` colour, transparent
//! outside. The logo's pixels are scaled by a whole number of pixels where the size allows, by
//! area coverage when it doesn't (16 and 32 px). The ICNS framing is written by hand over PNG
//! entries (`png` crate).

use super::lit_pixels;

/// ICNS entry types and the PNG size each holds (the @2x types repeat a size).
const ENTRIES: [(&[u8; 4], u32); 11] = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic13", 256),
    (b"ic14", 512),
];

/// Samples per pixel side for antialiasing.
const SS: u32 = 4;

fn colors() -> ([u8; 3], [u8; 3]) {
    let theme = crate::theme::Theme::dark_plus(true);
    let rgb = |color: Option<_>| {
        let (r, g, b) = jtui::theme::rgb_of(color.expect("a colour")).expect("an RGB colour");
        [r, g, b]
    };
    (rgb(theme.get("editor").bg), rgb(theme.get("splash.logo").fg))
}

/// Is (`x`, `y`) inside the square `[lo, hi]²` with corner radius `r`?
fn in_rounded_square(x: f64, y: f64, lo: f64, hi: f64, r: f64) -> bool {
    if x < lo || x > hi || y < lo || y > hi {
        return false;
    }
    let cx = x.clamp(lo + r, hi - r);
    let cy = y.clamp(lo + r, hi - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

/// The icon at `n` × `n` as RGBA bytes (straight alpha).
pub fn render(n: u32) -> Vec<u8> {
    let (bg, fg) = colors();
    let lit = lit_pixels();
    let (cols, rows) = (lit[0].len(), lit.len());
    let nf = f64::from(n);
    let side = nf * 824.0 / 1024.0;
    let lo = (nf - side) / 2.0;
    let hi = lo + side;
    let radius = nf * 185.0 / 1024.0;
    let fit = side * 0.75 / cols as f64;
    // A whole number of pixels per logo pixel when at least 1 fits, else a fraction.
    let scale = if fit >= 1.0 { fit.floor() } else { fit };
    let (lw, lh) = (cols as f64 * scale, rows as f64 * scale);
    let (left, top) = if fit >= 1.0 {
        (((nf - lw) / 2.0).floor(), ((nf - lh) / 2.0).floor())
    } else {
        ((nf - lw) / 2.0, (nf - lh) / 2.0)
    };
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for py in 0..n {
        for px in 0..n {
            let (mut inside, mut sum) = (0u32, [0u32; 3]);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = f64::from(px) + (f64::from(sx) + 0.5) / f64::from(SS);
                    let y = f64::from(py) + (f64::from(sy) + 0.5) / f64::from(SS);
                    if !in_rounded_square(x, y, lo, hi, radius) {
                        continue;
                    }
                    inside += 1;
                    let (lx, ly) = ((x - left) / scale, (y - top) / scale);
                    let on = lx >= 0.0
                        && ly >= 0.0
                        && (lx as usize) < cols
                        && (ly as usize) < rows
                        && lit[ly as usize][lx as usize];
                    let c = if on { fg } else { bg };
                    for i in 0..3 {
                        sum[i] += u32::from(c[i]);
                    }
                }
            }
            if inside > 0 {
                for s in sum {
                    out.push((s + inside / 2).checked_div(inside).unwrap_or(0) as u8);
                }
                out.push(((inside * 255 + SS * SS / 2) / (SS * SS)) as u8);
            } else {
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    out
}

fn png(n: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, n, n);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::High);
    enc.set_filter(png::Filter::Adaptive);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(&render(n)).unwrap();
    writer.finish().unwrap();
    bytes
}

/// The whole `.icns` file: `icns` + total length, then each entry as type + length + PNG.
pub fn icns() -> Vec<u8> {
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for (_, size) in ENTRIES {
        if !pngs.iter().any(|(s, _)| *s == size) {
            pngs.push((size, png(size)));
        }
    }
    let mut body = Vec::new();
    for (kind, size) in ENTRIES {
        let data = &pngs.iter().find(|(s, _)| *s == size).unwrap().1;
        body.extend_from_slice(kind);
        body.extend_from_slice(&(data.len() as u32 + 8).to_be_bytes());
        body.extend_from_slice(data);
    }
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&body);
    out
}

/// Split an `.icns` into its entries (type, PNG bytes), checking the framing: the lengths add up
/// and every type is known and appears once.
fn entries(bytes: &[u8]) -> Vec<([u8; 4], &[u8])> {
    assert_eq!(&bytes[..4], b"icns");
    assert_eq!(
        u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize,
        bytes.len()
    );
    let (mut at, mut out) = (8, Vec::new());
    while at < bytes.len() {
        let kind: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let len = u32::from_be_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        assert!(ENTRIES.iter().any(|(k, _)| **k == kind), "unknown type {kind:?}");
        assert!(out.iter().all(|(k, _)| *k != kind), "{kind:?} twice");
        out.push((kind, &bytes[at + 8..at + len]));
        at += len;
    }
    assert_eq!(at, bytes.len());
    out
}

/// A PNG's size and RGBA pixels.
fn decode(data: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// `assets/jed.icns` is the logo's pixels; `JED_WRITE_ICON=1` rewrites it after a logo change.
/// The entries are compared as decoded pixels, not bytes: the PNG encoder's deflate output may
/// differ between zlib backends and versions, the pixels may not.
#[test]
fn icns_matches_logo() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/jed.icns");
    if std::env::var_os("JED_WRITE_ICON").is_some() {
        std::fs::write(path, icns()).unwrap();
    }
    let on_disk = std::fs::read(path).unwrap_or_default();
    let stale = "assets/jed.icns is out of date: run JED_WRITE_ICON=1 scripts/check test matches_logo";
    assert!(on_disk.len() > 8, "{stale}");
    let found = entries(&on_disk);
    let want: Vec<[u8; 4]> = ENTRIES.iter().map(|(k, _)| **k).collect();
    let got: Vec<[u8; 4]> = found.iter().map(|(k, _)| *k).collect();
    assert_eq!(got, want, "{stale}");
    for ((kind, data), (_, size)) in found.iter().zip(ENTRIES) {
        let (w, h, pixels) = decode(data);
        assert!((w, h) == (size, size) && pixels == render(size), "{kind:?}: {stale}");
    }
}

/// The framing of a freshly written file parses back, each payload a PNG of its entry's size.
#[test]
fn icns_framing_parses_back() {
    let bytes = icns();
    let found = entries(&bytes);
    assert_eq!(found.len(), ENTRIES.len());
    for (kind, data) in found {
        let want = ENTRIES.iter().find(|(k, _)| **k == kind).unwrap().1;
        let (w, h, _) = decode(data);
        assert_eq!((w, h), (want, want), "{kind:?}");
    }
}

/// 16 and 32 px (the logo is scaled by a fraction there): transparent corners, an opaque centre
/// of the editor background, and some pixels toward the logo colour.
#[test]
fn icns_small_sizes_keep_the_logo_visible() {
    let (bg, fg) = colors();
    for n in [16usize, 32] {
        let img = render(n as u32);
        let px = |x: usize, y: usize| -> [u8; 4] { img[(y * n + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(px(0, 0)[3], 0, "{n}: corner");
        assert_eq!(px(n / 2, 0)[3], 0, "{n}: outside the square, above its middle");
        assert_eq!(px(n / 2, n / 5), [bg[0], bg[1], bg[2], 255], "{n}: background");
        let lit = img
            .chunks(4)
            .filter(|p| p[3] == 255 && (0..3).all(|i| p[i].abs_diff(fg[i]) < p[i].abs_diff(bg[i])))
            .count();
        assert!(lit >= n / 4, "{n}: only {lit} pixels nearer the logo colour");
    }
}

/// At 1024: transparent corner, background inside the square, the logo in whole 22 px blocks.
#[test]
fn icns_pixels_follow_the_grid() {
    let n = 1024usize;
    let img = render(n as u32);
    let px = |x: usize, y: usize| -> [u8; 4] { img[(y * n + x) * 4..][..4].try_into().unwrap() };
    let (bg, fg) = colors();
    let rgba = |c: [u8; 3]| [c[0], c[1], c[2], 255];
    assert_eq!(px(0, 0)[3], 0);
    assert_eq!(px(n - 1, n - 1)[3], 0);
    let partial = img.chunks(4).filter(|p| 0 < p[3] && p[3] < 255).count();
    assert!(
        partial > 100,
        "the rounded corners should be antialiased: {partial} partial pixels"
    );
    assert_eq!(px(90, 512), [0, 0, 0, 0], "outside the 824 px square");
    assert_eq!(
        px(105, 105),
        [0, 0, 0, 0],
        "inside the square's bounds, outside its rounded corner"
    );
    assert_eq!(px(200, 200), rgba(bg), "inside the rounded corner");
    assert_eq!(px(112, 512), rgba(bg));
    // Scale 22: the logo is 28 x 14 pixels, 616 x 308, so left = 204 and top = 358.
    let (s, left, top) = (22usize, 204usize, 358usize);
    let lit = lit_pixels();
    for (r, row) in lit.iter().enumerate() {
        for (c, &on) in row.iter().enumerate() {
            let want = rgba(if on { fg } else { bg });
            for (dx, dy) in [(0, 0), (s - 1, 0), (0, s - 1), (s - 1, s - 1), (10, 10)] {
                assert_eq!(
                    px(left + c * s + dx, top + r * s + dy),
                    want,
                    "logo pixel {r},{c} at {dx},{dy}"
                );
            }
        }
    }
}
