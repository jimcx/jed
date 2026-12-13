//! The terminal's image tab through the kitty graphics protocol, where the terminal answered the
//! start-up query (`jtui::terminal::graphics_supported`; `Graphics::enabled`). The picture is
//! scaled and cropped to the view's real pixels (`image::build`, over the checkerboard), then
//! transmitted once as a virtual placement (`a=T,U=1`, RGBA, zlib, base64 in 4096-byte chunks).
//! That work is too slow for a frame: `draw` queues a `Request`, `App::after_frame` builds it in
//! `spawn_blocking` (`ViewEvent::Graphics`), and `Graphics::arrived` puts the bytes into
//! `Graphics::out`, which `App::run` writes after the next frame; the cells are Unicode
//! placeholders (U+10EEEE, a row and a column diacritic, the image id as the foreground colour),
//! so anything drawn over them hides the picture and splits, scrolling and redraws need no
//! bookkeeping. It is sent again only when the frame, view size, scale, pan or cell size
//! changed; an image whose tab is gone is deleted (`Graphics::sweep`), the rest on exit and in
//! the panic hook (`jtui::terminal::track_image`).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::Arc;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::RgbaImage;
use ratatui::Frame;
use ratatui::layout::Rect;

use super::image::{build, checker_colours, outside_colour, pixel_at, raster_key};
use crate::image_tab::ImageTab;
use crate::theme::{self, Theme};
use jtui::style::Rgb;
use jtui::terminal::{delete_image, track_image};

/// The cell size assumed when the terminal doesn't report its pixels.
pub const DEFAULT_CELL: (u32, u32) = (8, 16);

/// What a transmission's payload carries per APC chunk (kitty's limit).
const CHUNK: usize = 4096;

/// kitty's row / column diacritics (`rowcolumn-diacritics.txt`): index = the number they stand
/// for, so an image can span this many cells either way.
const DIACRITICS: [u32; 297] = [
    0x0305, 0x030D, 0x030E, 0x0310, 0x0312, 0x033D, 0x033E, 0x033F, 0x0346, 0x034A, 0x034B, 0x034C, 0x0350, 0x0351,
    0x0352, 0x0357, 0x035B, 0x0363, 0x0364, 0x0365, 0x0366, 0x0367, 0x0368, 0x0369, 0x036A, 0x036B, 0x036C, 0x036D,
    0x036E, 0x036F, 0x0483, 0x0484, 0x0485, 0x0486, 0x0487, 0x0592, 0x0593, 0x0594, 0x0595, 0x0597, 0x0598, 0x0599,
    0x059C, 0x059D, 0x059E, 0x059F, 0x05A0, 0x05A1, 0x05A8, 0x05A9, 0x05AB, 0x05AC, 0x05AF, 0x05C4, 0x0610, 0x0611,
    0x0612, 0x0613, 0x0614, 0x0615, 0x0616, 0x0617, 0x0657, 0x0658, 0x0659, 0x065A, 0x065B, 0x065D, 0x065E, 0x06D6,
    0x06D7, 0x06D8, 0x06D9, 0x06DA, 0x06DB, 0x06DC, 0x06DF, 0x06E0, 0x06E1, 0x06E2, 0x06E4, 0x06E7, 0x06E8, 0x06EB,
    0x06EC, 0x0730, 0x0732, 0x0733, 0x0735, 0x0736, 0x073A, 0x073D, 0x073F, 0x0740, 0x0741, 0x0743, 0x0745, 0x0747,
    0x0749, 0x074A, 0x07EB, 0x07EC, 0x07ED, 0x07EE, 0x07EF, 0x07F0, 0x07F1, 0x07F3, 0x0816, 0x0817, 0x0818, 0x0819,
    0x081B, 0x081C, 0x081D, 0x081E, 0x081F, 0x0820, 0x0821, 0x0822, 0x0823, 0x0825, 0x0826, 0x0827, 0x0829, 0x082A,
    0x082B, 0x082C, 0x082D, 0x0951, 0x0953, 0x0954, 0x0F82, 0x0F83, 0x0F86, 0x0F87, 0x135D, 0x135E, 0x135F, 0x17DD,
    0x193A, 0x1A17, 0x1A75, 0x1A76, 0x1A77, 0x1A78, 0x1A79, 0x1A7A, 0x1A7B, 0x1A7C, 0x1B6B, 0x1B6D, 0x1B6E, 0x1B6F,
    0x1B70, 0x1B71, 0x1B72, 0x1B73, 0x1CD0, 0x1CD1, 0x1CD2, 0x1CDA, 0x1CDB, 0x1CE0, 0x1DC0, 0x1DC1, 0x1DC3, 0x1DC4,
    0x1DC5, 0x1DC6, 0x1DC7, 0x1DC8, 0x1DC9, 0x1DCB, 0x1DCC, 0x1DD1, 0x1DD2, 0x1DD3, 0x1DD4, 0x1DD5, 0x1DD6, 0x1DD7,
    0x1DD8, 0x1DD9, 0x1DDA, 0x1DDB, 0x1DDC, 0x1DDD, 0x1DDE, 0x1DDF, 0x1DE0, 0x1DE1, 0x1DE2, 0x1DE3, 0x1DE4, 0x1DE5,
    0x1DE6, 0x1DFE, 0x20D0, 0x20D1, 0x20D4, 0x20D5, 0x20D6, 0x20D7, 0x20DB, 0x20DC, 0x20E1, 0x20E7, 0x20E9, 0x20F0,
    0x2CEF, 0x2CF0, 0x2CF1, 0x2DE0, 0x2DE1, 0x2DE2, 0x2DE3, 0x2DE4, 0x2DE5, 0x2DE6, 0x2DE7, 0x2DE8, 0x2DE9, 0x2DEA,
    0x2DEB, 0x2DEC, 0x2DED, 0x2DEE, 0x2DEF, 0x2DF0, 0x2DF1, 0x2DF2, 0x2DF3, 0x2DF4, 0x2DF5, 0x2DF6, 0x2DF7, 0x2DF8,
    0x2DF9, 0x2DFA, 0x2DFB, 0x2DFC, 0x2DFD, 0x2DFE, 0x2DFF, 0xA66F, 0xA67C, 0xA67D, 0xA6F0, 0xA6F1, 0xA8E0, 0xA8E1,
    0xA8E2, 0xA8E3, 0xA8E4, 0xA8E5, 0xA8E6, 0xA8E7, 0xA8E8, 0xA8E9, 0xA8EA, 0xA8EB, 0xA8EC, 0xA8ED, 0xA8EE, 0xA8EF,
    0xA8F0, 0xA8F1, 0xAAB0, 0xAAB2, 0xAAB3, 0xAAB7, 0xAAB8, 0xAABE, 0xAABF, 0xAAC1, 0xFE20, 0xFE21, 0xFE22, 0xFE23,
    0xFE24, 0xFE25, 0xFE26, 0x10A0F, 0x10A38, 0x1D185, 0x1D186, 0x1D187, 0x1D188, 0x1D189, 0x1D1AA, 0x1D1AB, 0x1D1AC,
    0x1D1AD, 0x1D242, 0x1D243, 0x1D244,
];

/// A transmission to build off the UI thread (`Request::render`, from `App::after_frame`).
pub struct Request {
    pub tab: u64,
    pub key: [u64; 8],
    frame: Option<Arc<RgbaImage>>,
    pan: (f32, f32),
    scale: f32,
    /// The view in pixels and in cells.
    size: (u32, u32),
    cells: (u32, u32),
    checker: [Rgb; 2],
    outside: Rgb,
}

impl Request {
    /// Scales, composites and packs the picture into its transmission. Blocking: call from
    /// `spawn_blocking` (the raster, the zlib and the base64 take tens of ms on a big view).
    pub fn render(self) -> Vec<u8> {
        let (pw, ph) = self.size;
        let key = [
            self.key[0],
            self.key[1],
            self.key[2],
            self.key[3],
            self.key[4],
            self.key[5],
        ];
        let r = build(self.frame.as_deref(), self.pan, key, pw, ph, self.scale);
        let mut rgba = Vec::with_capacity((pw * ph) as usize * 4);
        for y in 0..ph {
            for x in 0..pw {
                let p = pixel_at(&r, x, y, self.checker, self.outside);
                rgba.extend_from_slice(&[p.0, p.1, p.2, 255]);
            }
        }
        transmit(image_id(self.tab), pw, ph, self.cells.0, self.cells.1, &rgba)
    }
}

/// The graphics state of the app: whether the terminal showed it supports the protocol, its
/// cell size in pixels, the bytes waiting to be written and what is in the terminal.
#[derive(Debug)]
pub struct Graphics {
    pub enabled: bool,
    /// One cell's size in pixels, re-read on resize.
    pub cell: (u32, u32),
    /// Escape sequences to write after the frame (`App::run`).
    pub out: Vec<u8>,
    /// Each transmitted image (by tab id) with the key it was sent for.
    sent: HashMap<u64, [u64; 8]>,
    /// The key each drawn image tab wants now.
    wanted: HashMap<u64, [u64; 8]>,
    /// Tabs with a transmission being built (one at a time each: a result for a key that is no
    /// longer wanted is dropped and the next frame asks again).
    in_flight: HashSet<u64>,
    /// Transmissions asked for by the frame, taken by `App::after_frame`.
    requests: Vec<Request>,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}

impl Default for Graphics {
    fn default() -> Self {
        Graphics {
            enabled: false,
            cell: DEFAULT_CELL,
            out: Vec::new(),
            sent: HashMap::new(),
            wanted: HashMap::new(),
            in_flight: HashSet::new(),
            requests: Vec::new(),
        }
    }
}

impl Graphics {
    /// Deletes the images of the tabs not in `live`.
    pub fn sweep(&mut self, live: &HashSet<u64>) {
        self.wanted.retain(|id, _| live.contains(id));
        let gone: Vec<u64> = self.sent.keys().filter(|id| !live.contains(id)).copied().collect();
        for tab in gone {
            self.sent.remove(&tab);
            let id = image_id(tab);
            self.out.extend_from_slice(delete_image(id).as_bytes());
            track_image(id, false);
        }
    }

    /// Whether any image is in the terminal or on its way.
    pub fn has_images(&self) -> bool {
        !self.sent.is_empty() || !self.wanted.is_empty()
    }

    /// Whether a transmission is being built.
    pub fn building(&self) -> bool {
        !self.in_flight.is_empty()
    }

    /// The transmissions the last frame asked for.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// A transmission was built: queued for writing unless its tab is gone or wants another key
    /// by now.
    pub fn arrived(&mut self, tab: u64, key: [u64; 8], bytes: Vec<u8>) {
        self.in_flight.remove(&tab);
        if self.wanted.get(&tab) == Some(&key) {
            self.out.extend_from_slice(&bytes);
            self.sent.insert(tab, key);
            track_image(image_id(tab), true);
        }
    }
}

/// The kitty image id of a tab: its id in 24 bits (the foreground colour carries it), never 0.
pub fn image_id(tab: u64) -> u32 {
    ((tab & 0xFF_FFFF) as u32).max(1)
}

/// Standard base64 with padding.
fn base64(data: &[u8]) -> Vec<u8> {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        out.push(A[(n >> 18) as usize & 63]);
        out.push(A[(n >> 12) as usize & 63]);
        out.push(if c.len() > 1 { A[(n >> 6) as usize & 63] } else { b'=' });
        out.push(if c.len() > 2 { A[n as usize & 63] } else { b'=' });
    }
    out
}

/// The sequences that transmit a `w × h` RGBA picture as image `id` with a virtual placement of
/// `cols × rows` cells.
pub fn transmit(id: u32, w: u32, h: u32, cols: u32, rows: u32, rgba: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    // (A write to a Vec can't fail.)
    let _ = z.write_all(rgba);
    let packed = base64(&z.finish().unwrap_or_default());
    let mut out = Vec::with_capacity(packed.len() + packed.len() / CHUNK * 8 + 96);
    let mut chunks = packed.chunks(CHUNK).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.peek().is_some());
        if first {
            let head = format!("\x1b_Ga=T,U=1,i={id},f=32,s={w},v={h},c={cols},r={rows},o=z,q=2,m={more};");
            out.extend_from_slice(head.as_bytes());
            first = false;
        } else {
            out.extend_from_slice(format!("\x1b_Gm={more};").as_bytes());
        }
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
    out
}

/// The placeholder cell for (`row`, `col`) of an image.
#[cfg(test)]
pub fn placeholder(row: usize, col: usize) -> String {
    let mut s = String::new();
    push_placeholder(&mut s, row, col);
    s
}

fn push_placeholder(s: &mut String, row: usize, col: usize) {
    s.push('\u{10EEEE}');
    for n in [row, col] {
        s.push(char::from_u32(DIACRITICS[n]).unwrap_or('\u{305}'));
    }
}

/// The most cells an image spans along an axis (the table's length).
pub const MAX_CELLS: u16 = DIACRITICS.len() as u16;

/// Draws a ready `tab` in `area` with the view `pw × ph` pixels (`cols × rows` cells times the
/// cell size): transmits it when it changed and fills the cells with placeholders.
pub fn draw(f: &mut Frame, area: Rect, tab: &mut ImageTab, theme: &Theme, g: &mut Graphics, (pw, ph): (u32, u32)) {
    let (cols, rows) = (
        u32::from(area.width.min(MAX_CELLS)),
        u32::from(area.height.min(MAX_CELLS)),
    );
    let id = tab.id;
    let (key6, scale) = raster_key(tab, pw, ph);
    let key = [
        key6[0],
        key6[1],
        key6[2],
        key6[3],
        key6[4],
        key6[5],
        u64::from(cols),
        u64::from(rows),
    ];
    g.wanted.insert(id, key);
    if g.sent.get(&id) != Some(&key) && g.in_flight.insert(id) {
        g.requests.push(Request {
            tab: id,
            key,
            frame: tab.frame.clone(),
            pan: tab.pan,
            scale,
            size: (pw, ph),
            cells: (cols, rows),
            checker: checker_colours(theme),
            outside: outside_colour(theme),
        });
    }
    let [ir, ig, ib] = [
        (image_id(id) >> 16) as u8,
        (image_id(id) >> 8) as u8,
        image_id(id) as u8,
    ];
    let fg = theme::pixel(ir, ig, ib, true);
    let out = f.buffer_mut();
    // One buffer for every cell's symbol (a frame has thousands of them).
    let mut symbol = String::with_capacity(12);
    for row in 0..rows as usize {
        for col in 0..cols as usize {
            let cell = &mut out[(area.x + col as u16, area.y + row as u16)];
            symbol.clear();
            push_placeholder(&mut symbol, row, col);
            cell.set_symbol(&symbol);
            cell.set_fg(fg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), b"");
        assert_eq!(base64(b"f"), b"Zg==");
        assert_eq!(base64(b"fo"), b"Zm8=");
        assert_eq!(base64(b"foo"), b"Zm9v");
        assert_eq!(base64(b"foobar"), b"Zm9vYmFy");
    }

    #[test]
    fn a_small_picture_is_one_chunk_with_the_keys() {
        let out = String::from_utf8(transmit(7, 2, 1, 3, 2, &[1, 2, 3, 255, 4, 5, 6, 255])).unwrap();
        assert!(
            out.starts_with("\x1b_Ga=T,U=1,i=7,f=32,s=2,v=1,c=3,r=2,o=z,q=2,m=0;"),
            "{out}"
        );
        assert!(out.ends_with("\x1b\\"));
        assert_eq!(out.matches("\x1b_G").count(), 1);
    }

    #[test]
    fn a_big_picture_is_chunked_at_4096_with_m_flags() {
        // Noise that doesn't compress away.
        let mut x = 12345u32;
        let rgba: Vec<u8> = (0..64 * 64 * 4)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        let out = String::from_utf8(transmit(9, 64, 64, 8, 4, &rgba)).unwrap();
        let chunks: Vec<&str> = out.split("\x1b\\").filter(|c| !c.is_empty()).collect();
        assert!(chunks.len() >= 3, "{} chunks", chunks.len());
        assert!(chunks[0].starts_with("\x1b_Ga=T,U=1,i=9,f=32,s=64,v=64,c=8,r=4,o=z,q=2,m=1;"));
        for (i, c) in chunks.iter().enumerate() {
            let payload = c.split_once(';').unwrap().1;
            if i + 1 < chunks.len() {
                assert_eq!(payload.len(), 4096, "chunk {i}");
            } else {
                assert!(payload.len() <= 4096 && !payload.is_empty());
                assert!(c.starts_with("\x1b_Gm=0;"), "{c}");
            }
            if i > 0 && i + 1 < chunks.len() {
                assert!(c.starts_with("\x1b_Gm=1;"));
            }
        }
    }

    #[test]
    fn placeholders_carry_row_and_column_diacritics() {
        assert_eq!(placeholder(0, 0), "\u{10EEEE}\u{305}\u{305}");
        assert_eq!(placeholder(1, 2), "\u{10EEEE}\u{30D}\u{30E}");
        assert_eq!(DIACRITICS.len(), 297);
        assert!(DIACRITICS.windows(2).all(|w| w[0] < w[1]), "ascending");
    }

    #[test]
    fn a_transmission_for_a_key_no_longer_wanted_is_dropped() {
        let mut g = Graphics::default();
        g.wanted.insert(5, [2; 8]);
        g.in_flight.insert(5);
        g.arrived(5, [1; 8], b"old".to_vec());
        assert!(g.out.is_empty() && g.sent.is_empty() && !g.building(), "stale: dropped");
        g.in_flight.insert(5);
        g.arrived(5, [2; 8], b"new".to_vec());
        assert_eq!(g.out, b"new");
        assert_eq!(g.sent.get(&5), Some(&[2; 8]));
        // A tab that was closed meanwhile: nothing written.
        g.out.clear();
        g.sweep(&HashSet::new());
        g.out.clear();
        g.arrived(5, [2; 8], b"late".to_vec());
        assert!(g.out.is_empty());
        track_image(image_id(5), false);
    }

    #[test]
    fn image_ids_are_never_zero_and_differ_between_tabs() {
        assert_eq!(image_id(0x100_0000), 1, "low 24 bits zero: not 0");
        assert_eq!(image_id(0), 1);
        assert_ne!(image_id(7), 0);
        assert_ne!(image_id(7), image_id(8));
        assert!(image_id(u64::MAX) <= 0xFF_FFFF);
    }

    #[test]
    fn sweep_deletes_only_the_images_of_gone_tabs() {
        let mut g = Graphics::default();
        g.sent.insert(3, [0; 8]);
        g.sent.insert(4, [0; 8]);
        g.sweep(&HashSet::from([4]));
        assert_eq!(String::from_utf8(std::mem::take(&mut g.out)).unwrap(), delete_image(3));
        assert!(g.has_images());
        g.sweep(&HashSet::new());
        assert_eq!(String::from_utf8(g.out).unwrap(), delete_image(4));
    }
}
