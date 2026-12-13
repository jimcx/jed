//! An image tab's model (`group::Tab::Image`): the file's path, size and modified time, its format,
//! the decoded frame (an `Arc<RgbaImage>` shared with split copies and the frontends, never
//! re-decoded per frame), and the view state (zoom, pan). It holds no app state and draws
//! nothing: `app/image.rs` loads it, `ui/image.rs` draws it as half blocks, jed-gui paints the
//! frame natively.
//!
//! View state: `Zoom::Fit` (the whole picture, never enlarged past 100 %) or a scale factor
//! (screen pixels per image pixel; a terminal cell is 1 × 2 "screen pixels" for half blocks).
//! `pan` is the image point at the view's centre, relative to the picture's centre, in image
//! pixels; it is clamped so the picture never leaves the view (and is 0 on an axis it fits).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use image::{ImageFormat, RgbaImage};

/// The zoom steps of Zoom In / Out.
pub const LEVELS: [f32; 8] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
/// Past this many pixels on a side, or `MAX_BYTES` decoded, an image is "too large".
pub const MAX_SIDE: u32 = 16384;
pub const MAX_BYTES: u64 = 512 * 1024 * 1024;
/// How many bytes `sniff` reads.
const SNIFF_LEN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zoom {
    Fit,
    Scale(f32),
}

/// What the tab shows.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Being decoded off the UI thread.
    Loading,
    Ready,
    /// Past the limits: "image too large (W × H)".
    TooLarge {
        width: u32,
        height: u32,
    },
    /// Doesn't decode (another group's tab of a file whose hex fallback is under way).
    Failed(String),
}

/// What a decode found.
#[derive(Debug, Clone)]
pub enum Outcome {
    Image {
        frame: Arc<RgbaImage>,
        format: ImageFormat,
        size: u64,
        mtime: Option<SystemTime>,
    },
    TooLarge {
        width: u32,
        height: u32,
        format: ImageFormat,
        size: u64,
        mtime: Option<SystemTime>,
    },
    /// The file didn't decode. `seen`: its size and mtime when they were read, so a tab that
    /// keeps its last picture doesn't decode the same bad file at every check.
    Failed {
        error: String,
        seen: Option<(u64, Option<SystemTime>)>,
    },
    /// A check found the file as the tab has it.
    Unchanged,
    /// The file is gone.
    Missing,
}

/// The half-block raster last drawn: the picture scaled to the view's pixels, kept while its
/// `key` (frame, view size, scale, pan) stays the same.
#[derive(Debug, Clone, Default)]
pub struct Raster {
    pub key: [u64; 6],
    pub width: u32,
    pub height: u32,
    /// The picture's part of the raster, `[x0, y0, x1, y1)`; the rest is the view's background.
    pub rect: [u32; 4],
    /// Straight (not premultiplied) RGBA per screen pixel, row by row; alpha 0 outside the picture.
    pub pixels: Vec<[u8; 4]>,
}

pub struct ImageTab {
    pub id: u64,
    pub path: PathBuf,
    pub state: State,
    pub format: Option<ImageFormat>,
    /// The file's size and modified time when it was decoded.
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub frame: Option<Arc<RgbaImage>>,
    /// Changes (to a process-unique number) whenever `frame` does, so caches key on it, not on
    /// the `Arc`'s address (a freed frame's address can be reused). Split copies share it.
    pub frame_gen: u64,
    /// The error of the last reload that failed while the picture was kept; cleared by a decode
    /// that succeeds. Warned about once, not at every disk check.
    pub reload_error: Option<String>,
    pub zoom: Zoom,
    pub pan: (f32, f32),
    /// The view's size in screen pixels (set by drawing; 0 before the first frame).
    pub viewport: (u32, u32),
    /// One terminal cell in the viewport's pixels (set by drawing, with `viewport`): 1 × 2 for
    /// half blocks, the terminal's cell size for kitty, the editor's cell in device pixels in
    /// jed-gui. Key and wheel pans move by whole cells.
    pub cell: (u32, u32),
    /// The file was deleted on disk: the last picture stays.
    pub deleted: bool,
    pub raster: Option<Raster>,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl ImageTab {
    /// A tab for `path` waiting for its decode.
    pub fn loading(path: PathBuf, zoom: Zoom) -> Self {
        ImageTab {
            id: next_id(),
            path,
            state: State::Loading,
            format: None,
            size: 0,
            mtime: None,
            frame: None,
            frame_gen: next_id(),
            reload_error: None,
            zoom,
            pan: (0.0, 0.0),
            viewport: (0, 0),
            cell: (1, 2),
            deleted: false,
            raster: None,
        }
    }

    /// A split's copy: the same frame, its own view state and id.
    pub fn copy(&self) -> Self {
        ImageTab {
            id: next_id(),
            path: self.path.clone(),
            state: self.state.clone(),
            format: self.format,
            size: self.size,
            mtime: self.mtime,
            frame: self.frame.clone(),
            frame_gen: self.frame_gen,
            reload_error: self.reload_error.clone(),
            zoom: self.zoom,
            pan: self.pan,
            viewport: self.viewport,
            cell: self.cell,
            deleted: self.deleted,
            raster: None,
        }
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }

    /// The picture's size in pixels.
    pub fn pixels(&self) -> Option<(u32, u32)> {
        self.frame.as_ref().map(|f| f.dimensions())
    }

    /// Takes a decode's result; true when the tab changed. Zoom and pan stay (clamped).
    pub fn apply(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Image {
                frame,
                format,
                size,
                mtime,
            } => {
                let same = self.state == State::Ready
                    && self.size == size
                    && self.mtime == mtime
                    && self.frame.as_ref().is_some_and(|f| **f == *frame);
                self.deleted = false;
                self.reload_error = None;
                if same {
                    return false;
                }
                self.state = State::Ready;
                self.frame = Some(frame);
                self.frame_gen = next_id();
                self.format = Some(format);
                self.size = size;
                self.mtime = mtime;
                self.raster = None;
                self.clamp_pan();
            }
            Outcome::TooLarge {
                width,
                height,
                format,
                size,
                mtime,
            } => {
                self.state = State::TooLarge { width, height };
                self.frame = None;
                self.frame_gen = next_id();
                self.format = Some(format);
                self.size = size;
                self.mtime = mtime;
                self.deleted = false;
                self.reload_error = None;
                self.raster = None;
            }
            // A reload of a tab with a picture keeps it (the next change decodes again).
            // (`seen` is `None` when the metadata couldn't be read either, e.g. permission denied:
            // the picture stays and the size / mtime stay as they were.)
            Outcome::Failed { seen, error } if self.frame.is_some() => {
                self.reload_error = Some(error);
                let Some((size, mtime)) = seen else { return false };
                let was = (self.size, self.mtime);
                (self.size, self.mtime) = (size, mtime);
                return was != (size, mtime);
            }
            Outcome::Failed { error, .. } => {
                self.state = State::Failed(error);
                self.frame = None;
                self.frame_gen = next_id();
                self.raster = None;
            }
            Outcome::Unchanged => {
                let was = self.deleted;
                self.deleted = false;
                return was;
            }
            Outcome::Missing => {
                let was = self.deleted;
                self.deleted = true;
                return !was;
            }
        }
        true
    }

    /// The scale that fits the whole picture in the view, never above 1.
    pub fn fit_scale(&self) -> f32 {
        let Some((w, h)) = self.pixels() else { return 1.0 };
        let (vw, vh) = self.viewport;
        if vw == 0 || vh == 0 {
            return 1.0;
        }
        (vw as f32 / w as f32).min(vh as f32 / h as f32).min(1.0)
    }

    /// Screen pixels per image pixel now.
    pub fn scale(&self) -> f32 {
        match self.zoom {
            Zoom::Fit => self.fit_scale(),
            Zoom::Scale(s) => s,
        }
    }

    /// The status bar's zoom: `Fit (37%)` or `200%`.
    pub fn zoom_label(&self) -> String {
        let pct = (self.scale() * 100.0).round() as u32;
        match self.zoom {
            Zoom::Fit => format!("Fit ({pct}%)"),
            Zoom::Scale(_) => format!("{pct}%"),
        }
    }

    pub fn zoom_in(&mut self) {
        let s = self.scale();
        let next = LEVELS
            .iter()
            .copied()
            .find(|&l| l > s * 1.0001)
            .unwrap_or(LEVELS[LEVELS.len() - 1]);
        self.set_scale(next);
    }

    pub fn zoom_out(&mut self) {
        let s = self.scale();
        // Already below the lowest level (a big picture's fit): nothing smaller to go to.
        if let Some(next) = LEVELS.iter().rev().copied().find(|&l| l < s * 0.9999) {
            self.set_scale(next);
        }
    }

    /// Sets a scale factor (any value; the GUI's continuous zoom), clamped to the levels' range
    /// (down to the fit scale when that is below the lowest level).
    pub fn set_scale(&mut self, s: f32) {
        let low = LEVELS[0].min(self.fit_scale()).max(0.001);
        let s = s.clamp(low, LEVELS[LEVELS.len() - 1]);
        self.zoom = Zoom::Scale(s);
        self.clamp_pan();
    }

    /// Zooms by `factor` (continuous, the GUI's wheel and pinch) keeping the image point under
    /// `at` fixed: `at` is the pointer's offset from the view's centre in screen pixels.
    pub fn zoom_at(&mut self, factor: f32, at: (f32, f32)) {
        // A gesture's closing event can carry no change: fit stays fit.
        if (factor - 1.0).abs() < 1e-6 {
            return;
        }
        let old = self.scale().max(f32::EPSILON);
        self.set_scale(old * factor);
        let new = self.scale().max(f32::EPSILON);
        self.pan.0 += at.0 / old - at.0 / new;
        self.pan.1 += at.1 / old - at.1 / new;
        self.clamp_pan();
    }

    pub fn actual_size(&mut self) {
        self.set_scale(1.0);
    }

    pub fn fit(&mut self) {
        self.zoom = Zoom::Fit;
        self.pan = (0.0, 0.0);
    }

    pub fn reset_pan(&mut self) {
        self.pan = (0.0, 0.0);
    }

    /// Moves the view by `dx`, `dy` screen pixels (positive: right / down), clamped.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        let s = self.scale().max(f32::EPSILON);
        self.pan.0 += dx / s;
        self.pan.1 += dy / s;
        self.clamp_pan();
    }

    /// The most the view can move from the centre, per axis, in image pixels.
    pub fn pan_limit(&self) -> (f32, f32) {
        let Some((w, h)) = self.pixels() else { return (0.0, 0.0) };
        let s = self.scale().max(f32::EPSILON);
        let (vw, vh) = self.viewport;
        let lim = |img: u32, view: u32| ((img as f32 - view as f32 / s) / 2.0).max(0.0);
        (lim(w, vw), lim(h, vh))
    }

    pub fn clamp_pan(&mut self) {
        let (lx, ly) = self.pan_limit();
        self.pan = (self.pan.0.clamp(-lx, lx), self.pan.1.clamp(-ly, ly));
    }

    /// Sets the cell size in the viewport's pixels (drawing does, each frame).
    pub fn set_cell(&mut self, w: u32, h: u32) {
        self.cell = (w.max(1), h.max(1));
    }

    /// Sets the view's size in screen pixels (drawing does, each frame).
    pub fn set_viewport(&mut self, w: u32, h: u32) {
        if self.viewport != (w, h) {
            self.viewport = (w, h);
            self.clamp_pan();
        }
    }

    /// The zoom as stored in a session: `None` for fit.
    pub fn stored_zoom(&self) -> Option<f32> {
        match self.zoom {
            Zoom::Fit => None,
            Zoom::Scale(s) => Some(s),
        }
    }

    /// The status bar's text for a ready picture: `W × H  PNG  12.3 KB  Fit (37%)`; else the state.
    pub fn status(&self) -> String {
        match &self.state {
            State::Loading => "Loading…".to_string(),
            State::TooLarge { width, height } => format!("image too large ({width} × {height})"),
            State::Failed(e) => format!("can't decode: {e}"),
            State::Ready => {
                let (w, h) = self.pixels().unwrap_or((0, 0));
                let format = self.format.map_or("", format_name);
                format!("{w} × {h}  {format}  {}  {}", human_size(self.size), self.zoom_label())
            }
        }
    }
}

pub fn format_name(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Gif => "GIF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Ico => "ICO",
        _ => "image",
    }
}

fn human_size(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// The image format `head` (a file's first bytes) starts with, among the supported ones. A BMP
/// needs a plausible header (two letters alone start plenty of text files).
pub fn sniff_bytes(head: &[u8]) -> Option<ImageFormat> {
    let f = image::guess_format(head).ok()?;
    match f {
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Ico => Some(f),
        ImageFormat::Bmp => {
            let dib = u32::from_le_bytes(head.get(14..18)?.try_into().ok()?);
            matches!(dib, 12 | 40 | 52 | 56 | 64 | 108 | 124).then_some(f)
        }
        _ => None,
    }
}

/// The format of the image file `path` is, by its first bytes (not its name); `None` for any
/// other file.
/// Blocking: call from spawn_blocking.
pub fn sniff(path: &Path) -> std::io::Result<Option<ImageFormat>> {
    use std::io::Read;
    let mut head = Vec::with_capacity(SNIFF_LEN);
    std::fs::File::open(path)?
        .take(SNIFF_LEN as u64)
        .read_to_end(&mut head)?;
    Ok(sniff_bytes(&head))
}

/// Reads `path`'s size and modified time and decodes it as `format` (the first frame), within
/// the limits. With `known` (the tab's size and mtime), a file unchanged since is `Unchanged`
/// without a decode.
/// Blocking: call from spawn_blocking.
pub fn decode(path: &Path, format: Option<ImageFormat>, known: Option<(u64, Option<SystemTime>)>) -> Outcome {
    use image::ImageDecoder;
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::Missing,
        Err(e) => {
            return Outcome::Failed {
                error: e.to_string(),
                seen: None,
            };
        }
    };
    let (size, mtime) = (meta.len(), meta.modified().ok());
    if known == Some((size, mtime)) {
        return Outcome::Unchanged;
    }
    let failed = |error: String| Outcome::Failed {
        error,
        seen: Some((size, mtime)),
    };
    let format = match format {
        Some(f) => f,
        None => match sniff(path) {
            Ok(Some(f)) => f,
            Ok(None) => return failed("not an image file".to_string()),
            Err(e) => return failed(e.to_string()),
        },
    };
    let read = || -> Result<Outcome, image::ImageError> {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut decoder = image::ImageReader::with_format(file, format).into_decoder()?;
        let (width, height) = decoder.dimensions();
        if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) * 4 > MAX_BYTES {
            return Ok(Outcome::TooLarge {
                width,
                height,
                format,
                size,
                mtime,
            });
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_BYTES);
        decoder.set_limits(limits)?;
        let frame = image::DynamicImage::from_decoder(decoder)?.into_rgba8();
        Ok(Outcome::Image {
            frame: Arc::new(frame),
            format,
            size,
            mtime,
        })
    };
    read().unwrap_or_else(|e| failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(w: u32, h: u32, viewport: (u32, u32)) -> ImageTab {
        let mut t = ImageTab::loading(PathBuf::from("a.png"), Zoom::Fit);
        t.state = State::Ready;
        t.frame = Some(Arc::new(RgbaImage::new(w, h)));
        t.viewport = viewport;
        t
    }

    #[test]
    fn a_failed_reload_without_metadata_keeps_the_picture() {
        let mut t = tab(4, 4, (40, 40));
        let (size, mtime) = (t.size, t.mtime);
        let gen_before = t.frame_gen;
        let changed = t.apply(Outcome::Failed {
            error: "permission denied".into(),
            seen: None,
        });
        assert!(!changed);
        assert!(t.frame.is_some() && t.state == State::Ready, "the picture stays");
        assert_eq!((t.size, t.mtime), (size, mtime));
        assert_eq!(t.frame_gen, gen_before);
        assert_eq!(t.reload_error.as_deref(), Some("permission denied"));
        t.apply(Outcome::Image {
            frame: Arc::new(RgbaImage::new(4, 4)),
            format: ImageFormat::Png,
            size: 1,
            mtime: None,
        });
        assert_eq!(t.reload_error, None, "a good decode clears it");
    }

    #[test]
    fn a_new_frame_gets_a_new_generation_the_raster_key_follows() {
        let mut t = tab(4, 4, (40, 40));
        let (g0, k0) = (t.frame_gen, crate::ui::raster_key_for_test(&t));
        t.apply(Outcome::Image {
            frame: Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 255]))),
            format: ImageFormat::Png,
            size: 1,
            mtime: None,
        });
        assert_ne!(t.frame_gen, g0);
        assert_ne!(crate::ui::raster_key_for_test(&t), k0);
        // A split copy shares the frame, so the generation.
        assert_eq!(t.copy().frame_gen, t.frame_gen);
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        RgbaImage::new(w, h).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn zoom_out_below_the_lowest_level_keeps_the_scale() {
        // 2000 × 1000 in a 100 × 40 view fits at 4 %, below the 10 % level.
        let mut t = tab(2000, 1000, (100, 40));
        assert!(t.fit_scale() < LEVELS[0]);
        let fit = t.fit_scale();
        t.zoom_out();
        assert_eq!(t.scale(), fit, "not enlarged to 10 %");
        t.zoom_in();
        assert_eq!(t.scale(), LEVELS[0], "zooming in goes to 10 %");
    }

    #[test]
    fn zoom_at_out_from_a_fit_below_the_lowest_level_never_enlarges() {
        let mut t = tab(2000, 1000, (100, 40));
        let fit = t.fit_scale();
        t.zoom_at(0.9, (10.0, 5.0));
        assert!(t.scale() <= fit * 1.0001, "{} vs {fit}", t.scale());
        t.zoom_at(1.05, (0.0, 0.0));
        assert!(t.scale() > fit, "and zooming in works");
    }

    #[test]
    fn cells_set_the_pan_step_unit() {
        let mut t = tab(10, 10, (40, 40));
        assert_eq!(t.cell, (1, 2));
        t.set_cell(0, 0);
        assert_eq!(t.cell, (1, 1), "never zero");
    }

    #[test]
    fn zoom_at_keeps_the_point_under_the_pointer() {
        let mut t = tab(1000, 1000, (200, 200));
        t.set_scale(1.0);
        t.pan = (100.0, -50.0);
        let at = (40.0, 30.0);
        // The image point under `at`, relative to the picture's centre.
        let under = |t: &ImageTab| (t.pan.0 + at.0 / t.scale(), t.pan.1 + at.1 / t.scale());
        let before = under(&t);
        t.zoom_at(2.0, at);
        assert!((t.scale() - 2.0).abs() < 1e-6);
        let after = under(&t);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
        t.zoom_at(0.5, at);
        assert!((t.pan.0 - 100.0).abs() < 1e-3 && (t.pan.1 + 50.0).abs() < 1e-3);
    }

    #[test]
    fn zoom_at_by_nothing_keeps_fit() {
        let mut t = tab(1000, 1000, (200, 200));
        t.zoom_at(1.0, (10.0, 10.0));
        assert_eq!(t.zoom, Zoom::Fit);
    }

    #[test]
    fn zoom_at_clamps_the_scale_and_the_pan() {
        let mut t = tab(100, 100, (200, 200));
        t.zoom_at(1000.0, (10.0, 10.0));
        assert_eq!(t.zoom, Zoom::Scale(16.0));
        t.zoom_at(0.0001, (10.0, 10.0));
        assert_eq!(t.zoom, Zoom::Scale(0.1));
        // Smaller than the view: centred.
        assert_eq!(t.pan, (0.0, 0.0));
    }

    #[test]
    fn zoom_steps_go_around_the_nearest_level() {
        let mut t = tab(1000, 1000, (100, 100));
        assert!((t.scale() - 0.1).abs() < 1e-6);
        t.zoom_in();
        assert_eq!(t.zoom, Zoom::Scale(0.25));
        t.zoom_in();
        t.zoom_in();
        assert_eq!(t.zoom, Zoom::Scale(1.0));
        t.zoom = Zoom::Scale(1.3);
        t.zoom_in();
        assert_eq!(t.zoom, Zoom::Scale(2.0));
        t.zoom = Zoom::Scale(1.3);
        t.zoom_out();
        assert_eq!(t.zoom, Zoom::Scale(1.0));
        for _ in 0..20 {
            t.zoom_in();
        }
        assert_eq!(t.zoom, Zoom::Scale(16.0));
        for _ in 0..20 {
            t.zoom_out();
        }
        assert_eq!(t.zoom, Zoom::Scale(0.1));
        t.actual_size();
        assert_eq!(t.zoom_label(), "100%");
        t.fit();
        assert_eq!(t.zoom_label(), "Fit (10%)");
    }

    #[test]
    fn fit_never_enlarges_past_actual_size() {
        let t = tab(10, 10, (200, 200));
        assert_eq!(t.fit_scale(), 1.0);
        assert_eq!(t.zoom_label(), "Fit (100%)");
        let t = tab(400, 100, (200, 200));
        assert_eq!(t.fit_scale(), 0.5);
    }

    #[test]
    fn panning_stays_inside_the_picture() {
        let mut t = tab(400, 100, (100, 100));
        t.actual_size();
        // 400 wide in a 100 wide view: 150 px of travel each way; the height fits.
        assert_eq!(t.pan_limit(), (150.0, 0.0));
        t.pan_by(1000.0, 1000.0);
        assert_eq!(t.pan, (150.0, 0.0));
        t.pan_by(-1000.0, 0.0);
        assert_eq!(t.pan, (-150.0, 0.0));
        t.reset_pan();
        assert_eq!(t.pan, (0.0, 0.0));
        // Zoomed out so it fits: no travel, and a pan made before is pulled back.
        t.pan = (100.0, 0.0);
        t.fit();
        t.set_viewport(1000, 1000);
        assert_eq!(t.pan, (0.0, 0.0));
    }

    #[test]
    fn a_png_is_an_image_by_its_bytes_not_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let named_txt = dir.path().join("pic.txt");
        std::fs::write(&named_txt, png_bytes(3, 2)).unwrap();
        assert_eq!(sniff(&named_txt).unwrap(), Some(ImageFormat::Png));
        let random = dir.path().join("noise.png");
        std::fs::write(&random, (0..200u32).map(|i| (i * 37 % 251) as u8).collect::<Vec<_>>()).unwrap();
        assert_eq!(sniff(&random).unwrap(), None);
        let text = dir.path().join("bm.txt");
        std::fs::write(&text, "BM is a short story, not a bitmap at all").unwrap();
        assert_eq!(sniff(&text).unwrap(), None);
    }

    #[test]
    fn decode_reads_the_frame_and_checks_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("a.png");
        std::fs::write(&ok, png_bytes(3, 2)).unwrap();
        let Outcome::Image { frame, size, mtime, .. } = decode(&ok, None, None) else {
            panic!("decodes")
        };
        assert_eq!(frame.dimensions(), (3, 2));
        assert!(matches!(decode(&ok, None, Some((size, mtime))), Outcome::Unchanged));
        let strip = dir.path().join("strip.png");
        std::fs::write(&strip, png_bytes(20000, 1)).unwrap();
        assert!(matches!(
            decode(&strip, None, None),
            Outcome::TooLarge {
                width: 20000,
                height: 1,
                ..
            }
        ));
        let bad = dir.path().join("bad.png");
        let mut bytes = png_bytes(8, 8);
        bytes.truncate(bytes.len() / 2);
        std::fs::write(&bad, bytes).unwrap();
        assert!(matches!(decode(&bad, None, None), Outcome::Failed { .. }));
        assert!(matches!(
            decode(&dir.path().join("nope.png"), None, None),
            Outcome::Missing
        ));
    }

    #[test]
    fn the_status_text_names_size_format_file_size_and_zoom() {
        let mut t = tab(640, 480, (100, 100));
        t.format = Some(ImageFormat::Png);
        t.size = 2048;
        assert_eq!(t.status(), "640 × 480  PNG  2.0 KB  Fit (16%)");
        t.state = State::TooLarge {
            width: 20000,
            height: 100,
        };
        assert_eq!(t.status(), "image too large (20000 × 100)");
    }
}
