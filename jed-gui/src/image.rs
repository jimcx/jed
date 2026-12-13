//! An image tab painted natively (image_viewer-c): the core's decoded frame (`App::group_image`)
//! as a gpui `RenderImage`, drawn at device-pixel resolution with smooth scaling, centred and
//! panned by the tab's own zoom / pan (a float scale in device pixels per image pixel, so
//! sessions, splits and the status bar agree), over a checkerboard where the picture has
//! transparency. The GUI never decodes: the RGBA frame becomes BGRA once per (tab, frame) and is
//! cached in the `Root` (`ImageCache`); a big frame converts on gpui's background pool (the group shows
//! its status text until it is done). Loading, too large and failed show the core's status text
//! centred. Input (`Root::image_pointer` / `image_wheel` / `image_pinch`): a drag pans (grab /
//! grabbing pointer), Cmd+wheel (macOS) / Ctrl+wheel (elsewhere) and a pinch zoom around the
//! pointer, the plain wheel pans (Shift: sideways).

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Bounds, Context, Corners, Hsla, Modifiers, Pixels, Point, RenderImage, Task, Window, point, px, size};
use image::{Frame, RgbaImage};
use jed::gui::jtui::style::Rgb;
use jed::gui::{GroupContent, GroupId, ImageState};

use crate::editor::{Frame as UiFrame, TabFont, hsla, paint_ui_centred};
use crate::root::Root;

/// Frames with more pixels than this convert on a blocking thread (about 8 MB of RGBA: a few ms).
const SYNC_PIXELS: u64 = 2 << 20;
/// A checkerboard square, in logical pixels (rounded to whole device pixels).
const CHECKER: f32 = 8.0;
/// Squares per side of the cached checkerboard tile (even, so tiles meet in step): a view is
/// covered by a few dozen `paint_image` calls however big it is.
const CHECKER_TILE: u32 = 32;
/// The zoom per line of Cmd / Ctrl+wheel: `exp(lines * ZOOM_PER_LINE)`.
const ZOOM_PER_LINE: f32 = 0.05;

/// One group's converted frame.
struct Entry {
    tab: u64,
    /// The core's frame this was made from: the cache key with `tab` (the `Arc` is held, so its
    /// address is never reused while the entry stands).
    frame: Arc<RgbaImage>,
    /// `None` while a big frame converts.
    render: Option<(Arc<RenderImage>, bool)>,
    /// The layout pass that last showed it.
    seen: u64,
    _task: Option<Task<()>>,
}

/// Where a group's picture was painted last (window pixels), for the tests.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Painted {
    pub picture: Bounds<Pixels>,
    pub pixels: (u32, u32),
}

/// A checkerboard tile's colours and square size in device pixels.
type TileKey = ([Rgb; 2], u32);

#[derive(Default)]
pub(crate) struct ImageCache {
    map: HashMap<GroupId, Entry>,
    /// Images no group shows any more: the window drops them from its atlas.
    dropped: Vec<Arc<RenderImage>>,
    pub painted: HashMap<GroupId, Painted>,
    /// Layout passes so far (`sweep`).
    pass: u64,
    /// The window's scale factor as last laid out (device pixels per logical pixel).
    pub scale_factor: f32,
    /// The checkerboard tile for (colours, square size in device pixels).
    tile: Option<(TileKey, Arc<RenderImage>)>,
}

impl ImageCache {
    /// Ends the editor area's layout pass: forgets the groups no pass has shown for a while
    /// (closed, or showing another tab). The terminal area lays out its own groups in its own
    /// pass, so an entry survives two of the editor's.
    pub(crate) fn sweep(&mut self) {
        self.pass += 1;
        let pass = self.pass;
        let gone: Vec<GroupId> = self
            .map
            .iter()
            .filter(|(_, e)| e.seen + 2 < pass)
            .map(|(g, _)| *g)
            .collect();
        for g in gone {
            self.drop_entry(g);
            self.painted.remove(&g);
        }
    }

    /// The checkerboard tile for `colours` at scale factor `sf`, and its logical size.
    fn checker(&mut self, colours: [Rgb; 2], sf: f32) -> (Arc<RenderImage>, Pixels) {
        let square = (CHECKER * sf).round().max(1.0) as u32;
        let key = (colours, square);
        if self.tile.as_ref().is_none_or(|(k, _)| *k != key) {
            if let Some((_, old)) = self.tile.take() {
                self.dropped.push(old);
            }
            let side = square * CHECKER_TILE;
            let buf = image::RgbaImage::from_fn(side, side, |x, y| {
                let Rgb(r, g, b) = colours[((x / square + y / square) % 2) as usize];
                image::Rgba([b, g, r, 255])
            });
            self.tile = Some((key, Arc::new(RenderImage::new(vec![Frame::new(buf)]))));
        }
        let tile = self.tile.as_ref().expect("just set").1.clone();
        (tile, px((square * CHECKER_TILE) as f32 / sf))
    }

    fn drop_entry(&mut self, g: GroupId) {
        if let Some(e) = self.map.remove(&g)
            && let Some((r, _)) = e.render
        {
            self.dropped.push(r);
        }
    }

    /// The id of group `g`'s converted image (tests: one conversion per frame).
    #[cfg(test)]
    pub(crate) fn render_id(&self, g: GroupId) -> Option<usize> {
        self.map.get(&g)?.render.as_ref().map(|(r, _)| r.id.0)
    }

    /// Takes the images to drop from the window's atlas.
    pub(crate) fn release(&mut self, window: &mut Window) {
        for r in self.dropped.drain(..) {
            let _ = window.drop_image(r);
        }
    }
}

/// The checkerboard tiles (`size` a side, anchored at `picture`'s corner) that cover `shown`.
fn checker_tiles(picture: Bounds<Pixels>, shown: Bounds<Pixels>, size: Pixels) -> Vec<Bounds<Pixels>> {
    let first = |from: Pixels, at: Pixels| ((from - at) / size).floor() as i32;
    let (x0, y0) = (first(shown.left(), picture.left()), first(shown.top(), picture.top()));
    let (x1, y1) = (
        first(shown.right(), picture.left()),
        first(shown.bottom(), picture.top()),
    );
    let mut out = Vec::new();
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            out.push(Bounds::new(
                picture.origin + point(size * tx as f32, size * ty as f32),
                gpui::size(size, size),
            ));
        }
    }
    out
}

/// The frame as BGRA (what gpui draws), and whether any pixel is not opaque.
fn convert(frame: &RgbaImage) -> (Arc<RenderImage>, bool) {
    let mut buf = frame.clone();
    let mut transparent = false;
    for p in buf.as_chunks_mut::<4>().0 {
        transparent |= p[3] != 255;
        p.swap(0, 2);
    }
    (Arc::new(RenderImage::new(vec![Frame::new(buf)])), transparent)
}

/// A group's picture ready to paint.
pub(crate) struct LaidImage {
    /// The converted frame; `None` shows `status` instead.
    render: Option<Arc<RenderImage>>,
    transparent: bool,
    /// The content area, and the picture (snapped to device pixels) in window pixels.
    view: Bounds<Pixels>,
    picture: Bounds<Pixels>,
    status: String,
    /// The checkerboard tile (an opaque image of `CHECKER_TILE` squares a side) and its logical
    /// size; `None` until the picture is known to need one.
    checker: Option<(Arc<RenderImage>, Pixels)>,
    checker_colours: [Rgb; 2],
    text: Hsla,
    font: TabFont,
}

impl LaidImage {
    pub(crate) fn paint(&self, window: &mut Window, cx: &mut App) {
        let Some(image) = &self.render else {
            paint_ui_centred(&self.status, self.view, &self.font, self.text, window, cx);
            return;
        };
        let shown = self.picture.intersect(&self.view);
        if shown.size.width <= px(0.) || shown.size.height <= px(0.) {
            return;
        }
        if self.transparent
            && let Some((tile, size)) = &self.checker
        {
            for at in checker_tiles(self.picture, shown, *size) {
                let _ = window.paint_image(shown, at, Corners::default(), tile.clone(), 0, false);
            }
        }
        let _ = window.paint_image(self.view, self.picture, Corners::default(), image.clone(), 0, false);
    }
}

impl Root {
    /// Group `g`'s picture laid out in `area` (window pixels, the content area), or `None` when
    /// its active tab is not an image. Tells the tab its view's size in device pixels.
    pub(crate) fn typeset_image(
        &mut self,
        g: GroupId,
        area: Bounds<Pixels>,
        window: &Window,
        font: &TabFont,
        cx: &mut Context<Self>,
    ) -> Option<LaidImage> {
        let sf = window.scale_factor();
        self.img.scale_factor = sf;
        let device = |v: Pixels| (f32::from(v) * sf).round().max(0.0) as u32;
        let (vw, vh) = (device(area.size.width), device(area.size.height));
        let view = self.app.group_image(g, (vw, vh))?;
        let theme = &self.app.theme;
        let mut laid = LaidImage {
            render: None,
            transparent: false,
            view: area,
            picture: Bounds::new(area.origin, size(px(0.), px(0.))),
            status: view.status.clone(),
            checker: None,
            checker_colours: [
                theme.neutral("image.checkerLight").bg.unwrap_or(Rgb(0x3C, 0x3C, 0x3C)),
                theme.neutral("image.checkerDark").bg.unwrap_or(Rgb(0x2B, 0x2B, 0x2B)),
            ],
            text: theme.neutral("editor").fg.map_or_else(Hsla::default, hsla),
            font: font.clone(),
        };
        let frame = match (&view.state, &view.frame) {
            (ImageState::Ready, Some(f)) => f.clone(),
            _ => {
                self.img.drop_entry(g);
                self.img.painted.remove(&g);
                return Some(laid);
            }
        };
        let current = self
            .img
            .map
            .get(&g)
            .is_some_and(|e| e.tab == view.tab && Arc::ptr_eq(&e.frame, &frame));
        if !current {
            self.img.drop_entry(g);
            let (w, h) = frame.dimensions();
            let mut entry = Entry {
                tab: view.tab,
                frame: frame.clone(),
                render: None,
                seen: 0,
                _task: None,
            };
            if u64::from(w) * u64::from(h) <= SYNC_PIXELS {
                entry.render = Some(convert(&frame));
            } else {
                let (tab, source) = (view.tab, frame.clone());
                let work = {
                    let source = source.clone();
                    cx.background_executor().spawn(async move { convert(&source) })
                };
                entry._task = Some(cx.spawn(async move |this, cx| {
                    let done = work.await;
                    this.update(cx, |root, cx| {
                        if let Some(e) = root.img.map.get_mut(&g)
                            && e.tab == tab
                            && Arc::ptr_eq(&e.frame, &source)
                        {
                            e.render = Some(done);
                            cx.notify();
                        }
                    })
                    .ok();
                }));
            }
            self.img.map.insert(g, entry);
        }
        let entry = self.img.map.get_mut(&g)?;
        entry.seen = self.img.pass;
        let Some((render, transparent)) = entry.render.clone() else {
            // Still converting: say so instead of showing the group blank.
            laid.status = "Loading…".to_string();
            return Some(laid);
        };
        let (w, h) = frame.dimensions();
        // The picture in device pixels from the view's top left: the view's centre is at image
        // point (w / 2 + pan.x, h / 2 + pan.y).
        let at = |view_px: u32, len: u32, pan: f32| {
            let s = view.scale;
            let x0 = view_px as f32 / 2.0 - (len as f32 / 2.0 + pan) * s;
            let x1 = x0 + len as f32 * s;
            (x0.round(), x1.round())
        };
        let ((x0, x1), (y0, y1)) = (at(vw, w, view.pan.0), at(vh, h, view.pan.1));
        let origin = area.origin + point(px(x0 / sf), px(y0 / sf));
        laid.picture = Bounds::new(origin, size(px((x1 - x0) / sf), px((y1 - y0) / sf)));
        laid.render = Some(render);
        laid.transparent = transparent;
        if transparent {
            laid.checker = Some(self.img.checker(laid.checker_colours, sf));
        }
        self.img.painted.insert(
            g,
            Painted {
                picture: laid.picture,
                pixels: (w, h),
            },
        );
        Some(laid)
    }

    fn image_group_at(&self, frame: &UiFrame, position: Point<Pixels>) -> Option<(GroupId, Bounds<Pixels>)> {
        frame
            .area
            .groups
            .iter()
            .find_map(|g| (g.content == GroupContent::Image && g.rect.contains(&position)).then_some((g.id, g.rect)))
    }

    fn image_free(&self) -> bool {
        !self.app.mouse_taken() && self.app.context_menu.is_none()
    }

    /// The pointer over an image: a press focuses the group and starts a pan, a drag pans, the
    /// release ends it; the pointer is an open hand over the picture, a closed one while
    /// dragging. True when it took the event.
    pub(crate) fn image_pointer(
        &mut self,
        what: crate::root::Pointer,
        position: Point<Pixels>,
        frame: &UiFrame,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::root::Pointer;
        let sf = self.img.scale_factor.max(1.0);
        if what == Pointer::Drag
            && let Some((g, last)) = self.img_drag
        {
            let d = position - last;
            self.app.image_pan_by(g, f32::from(d.x) * sf, f32::from(d.y) * sf);
            self.img_drag = Some((g, position));
            self.set_pointer_shape(jed::gui::Pointer::Named("grabbing"), cx);
            self.turn(cx);
            return true;
        }
        if what == Pointer::Up && self.img_drag.take().is_some() {
            let shape = if self.image_group_at(frame, position).is_some() {
                jed::gui::Pointer::Named("grab")
            } else {
                jed::gui::Pointer::Default
            };
            self.set_pointer_shape(shape, cx);
            return true;
        }
        if !self.image_free() {
            return false;
        }
        let Some((g, _)) = self.image_group_at(frame, position) else {
            return false;
        };
        match what {
            Pointer::Down => {
                self.app.image_press(g);
                self.img_drag = Some((g, position));
                self.set_pointer_shape(jed::gui::Pointer::Named("grabbing"), cx);
                self.turn(cx);
                true
            }
            Pointer::Moved => {
                self.set_pointer_shape(jed::gui::Pointer::Named("grab"), cx);
                true
            }
            _ => false,
        }
    }

    /// The wheel over an image: with the zoom modifier it zooms around the pointer, else pans
    /// (Shift: sideways). `dx`, `dy` are columns and lines as `wheel` gets them. True when the
    /// pointer is over an image.
    pub(crate) fn image_wheel(
        &mut self,
        dx: f32,
        dy: f32,
        position: Point<Pixels>,
        modifiers: Modifiers,
        frame: &UiFrame,
    ) -> bool {
        if !self.image_free() {
            return false;
        }
        let Some((g, area)) = self.image_group_at(frame, position) else {
            return false;
        };
        let sf = self.img.scale_factor.max(1.0);
        let zoom = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        if zoom {
            self.image_zoom(g, area, position, (dy * ZOOM_PER_LINE).exp());
            return true;
        }
        let (mut x, mut y) = (
            dx * f32::from(frame.metrics.advance),
            dy * f32::from(frame.metrics.line_height),
        );
        if modifiers.shift {
            (x, y) = (y, 0.0);
        }
        self.app.image_pan_by(g, x * sf, y * sf);
        true
    }

    /// A pinch of `delta` (0.1: 10 % bigger) at `position`. True when it is over an image.
    pub(crate) fn image_pinch(&mut self, delta: f32, position: Point<Pixels>, frame: &UiFrame) -> bool {
        if !self.image_free() {
            return false;
        }
        let Some((g, area)) = self.image_group_at(frame, position) else {
            return false;
        };
        self.image_zoom(g, area, position, (1.0 + delta).max(0.01));
        true
    }

    fn image_zoom(&mut self, g: GroupId, area: Bounds<Pixels>, position: Point<Pixels>, factor: f32) {
        let sf = self.img.scale_factor.max(1.0);
        let d = position - area.center();
        self.app
            .image_zoom_at(g, factor, (f32::from(d.x) * sf, f32::from(d.y) * sf));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checker_tiles_cover_a_big_view_in_few_calls() {
        let picture = Bounds::new(point(px(-3000.), px(-2000.)), size(px(9000.), px(6000.)));
        let shown = Bounds::new(point(px(0.), px(0.)), size(px(2000.), px(1200.)));
        let tiles = checker_tiles(picture, shown, px(256.));
        assert!(tiles.len() <= 60, "{}", tiles.len());
        assert!(tiles.iter().any(|t| t.contains(&shown.origin)));
        assert!(tiles.iter().any(|t| t.contains(&shown.bottom_right())));
        // Tiles sit on the picture's grid.
        assert!(
            tiles
                .iter()
                .all(|t| ((t.left() - picture.left()) / px(256.)).fract().abs() < 1e-4)
        );
    }
}
