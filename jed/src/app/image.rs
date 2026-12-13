//! Image tabs in the app (`image_tab::ImageTab`, drawn by `ui::image`): an image file opened
//! from anywhere arrives as `Loaded::Image` (sniffed by its bytes); its tab appears at once in a
//! loading state and the decode runs in `spawn_blocking` (`start_image_job` →
//! `ViewEvent::Image` → `image_decoded`, applied to every tab of the path: split copies share
//! the frame). A file that doesn't decode is replaced by its hex tab with a notice. Changes on
//! disk are checked by `check_image` (`disk.rs`); "View: Reopen as Hex / Image" swap a tab in
//! place; the zoom / pan commands (`image_command`; every other editor command does nothing
//! there); Cmd+C copies the file's path.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::ImageFormat;

use super::files::OpenRequest;
use super::{App, AppEvent, Focus, Level};
use crate::clipboard::Copied;
use crate::command::{Command, Motion};
use crate::group::Tab;
use crate::image_tab::{self, ImageTab, Outcome, State, Zoom};

/// What an arrow key pans by, in cells (the tab's `cell` converts to pixels): 4 columns across, 2 rows down.
const KEY_PAN: (f32, f32) = (4.0, 2.0);

impl App {
    /// The active tab's image, if it is one.
    pub fn active_image(&self) -> Option<&ImageTab> {
        self.group().active_image()
    }

    /// Deletes the terminal images of image tabs that are gone (after a frame; `ui::kitty`).
    pub(super) fn sweep_images(&mut self) {
        if self.graphics.has_images() {
            let live = self.groups.image_tabs().map(|t| t.id).collect();
            self.graphics.sweep(&live);
        }
    }

    /// Builds the transmissions the frame asked for off the UI thread → `ViewEvent::Graphics`.
    pub(super) fn start_graphics_jobs(&mut self) {
        for req in self.graphics.take_requests() {
            let tx = self.tx.clone();
            tokio::task::spawn_blocking(move || {
                let (tab, key) = (req.tab, req.key);
                let bytes = crate::perf::time("image.kitty", || req.render());
                let _ = tx.send(AppEvent::View(super::hex::ViewEvent::Graphics { tab, key, bytes }));
            });
        }
    }

    /// Writes the graphics sequences the frame produced (transmissions, deletions) to the
    /// terminal, right after it: kitty shows the placeholders once the image arrives.
    pub(super) fn write_graphics(&mut self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        if self.graphics.out.is_empty() {
            return Ok(());
        }
        out.write_all(&std::mem::take(&mut self.graphics.out))?;
        out.flush()
    }

    /// The command line's file is an image (`main`): its tab, focused, decoded once started.
    pub fn open_initial_image(&mut self, path: PathBuf) {
        self.group_mut()
            .open_tab(Tab::Image(Box::new(ImageTab::loading(path, Zoom::Fit))));
        self.ui.focus = Focus::Editor;
    }

    /// Decodes `path` off the UI thread → `ViewEvent::Image` → `image_decoded`. `known`: the
    /// size and mtime a tab has, so an unchanged file isn't decoded again (a disk check).
    pub(super) fn start_image_job(
        &mut self,
        path: PathBuf,
        format: Option<ImageFormat>,
        known: Option<(u64, Option<SystemTime>)>,
    ) {
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let outcome = crate::perf::time("image.decode", || image_tab::decode(&path, format, known));
            let _ = tx.send(AppEvent::View(super::hex::ViewEvent::Image { path, outcome }));
        });
    }

    /// Starts the decode of every image tab still loading (a restored session's, the command
    /// line's), once per file.
    pub(super) fn start_image_jobs(&mut self) {
        let mut paths: Vec<PathBuf> = Vec::new();
        for t in self.groups.image_tabs() {
            if t.state == State::Loading && !paths.contains(&t.path) {
                paths.push(t.path.clone());
            }
        }
        for path in paths {
            self.start_image_job(path, None, None);
        }
    }

    /// A decode (or disk check) finished: its outcome into every tab of `path`. A file that
    /// doesn't decode is shown as hex, with a notice naming the error.
    pub(crate) fn image_decoded(&mut self, path: PathBuf, outcome: Outcome) {
        let failed = match &outcome {
            Outcome::Failed { error, .. } => Some(error.clone()),
            _ => None,
        };
        // A reload that fails keeps the last picture (`ImageTab::apply`) and only warns.
        let had_picture = self.groups.image_tabs().any(|t| t.path == path && t.frame.is_some());
        // A reload that failed the same way before was warned about already.
        let repeat = failed.as_ref().is_some_and(|e| {
            let tabs: Vec<_> = self.groups.image_tabs().filter(|t| t.path == path).collect();
            !tabs.is_empty()
                && tabs
                    .iter()
                    .all(|t| t.frame.is_some() && t.reload_error.as_ref() == Some(e))
        });
        let mut changed = false;
        for t in self.groups.image_tabs_mut().filter(|t| t.path == path) {
            changed |= t.apply(outcome.clone());
        }
        if let Outcome::Image { .. } = outcome {
            tracing::info!(path = %path.display(), "image decoded");
            self.disk.reloads += 1;
        }
        self.disk.checked += 1;
        if let Some(e) = failed
            && !repeat
        {
            let text = format!("{}: can't decode the image: {e}", path.display());
            self.notify(Level::Warning, text);
            if !had_picture && self.group().find_image(&path).is_some() && !self.opening.contains_key(&path) {
                let focus = self.ui.focus == Focus::Editor;
                self.start_open(
                    path,
                    OpenRequest {
                        focus,
                        raw: true,
                        reopen: true,
                        ..Default::default()
                    },
                );
            }
        }
        if changed {
            self.needs_redraw = true;
        }
    }

    /// Checks `path`'s image tabs against disk off the UI thread: the file decoded again when
    /// its size or mtime changed, the tabs marked deleted when it is gone.
    pub(super) fn check_image(&mut self, path: PathBuf) {
        let known = self
            .groups
            .image_tabs()
            .find(|t| t.path == path && t.state != State::Loading)
            .map(|t| (t.size, t.mtime));
        if known.is_some() {
            self.start_image_job(path, None, known);
        }
    }

    /// The active group's image tab of `path` shown, else another group's copied into a new tab
    /// (the frame shared, no decode). False when no group has one.
    pub(super) fn show_image(&mut self, path: &Path, focus: bool) -> bool {
        if let Some(i) = self.group().find_image(path) {
            self.activate_tab(i);
        } else {
            let other = self.groups.ids().into_iter().find_map(|id| {
                let g = self.groups.get(id)?;
                Some(g.tabs[g.find_image(path)?].image()?.copy())
            });
            let Some(copy) = other else { return false };
            if let Some((buf, _)) = self.active_mut() {
                buf.seal_undo();
            }
            self.group_mut().open_tab(Tab::Image(Box::new(copy)));
            self.reveal_active();
        }
        if focus {
            self.ui.focus = Focus::Editor;
        }
        true
    }

    /// An image file arrived (`opened`): its tab in the active group (decoding; beside the
    /// active tab, which stays active, when a later open superseded this one).
    pub(super) fn add_image_tab(&mut self, path: PathBuf, format: ImageFormat, focus: bool, beside: bool) {
        if let Some((buf, _)) = self.active_mut() {
            buf.seal_undo();
        }
        match self.group().find_image(&path) {
            Some(i) if !beside => self.group_mut().active = i,
            Some(_) => return,
            None => {
                let tab = Tab::Image(Box::new(ImageTab::loading(path.clone(), Zoom::Fit)));
                let group = self.group_mut();
                let (active, empty) = (group.active, group.tabs.is_empty());
                group.open_tab(tab);
                if beside && !empty {
                    group.active = active;
                }
                self.start_image_job(path.clone(), Some(format), None);
            }
        }
        if focus && !beside {
            self.ui.focus = Focus::Editor;
        }
        self.reveal_active();
    }

    /// "View: Reopen as Image": the active hex tab's file in an image tab in its place. A file
    /// that doesn't decode comes back as hex, with a notice.
    pub(super) fn reopen_as_image(&mut self) {
        let Some(h) = self.group().active_hex() else {
            return tracing::debug!("not in a hex view");
        };
        let path = h.path.clone();
        let i = self.group().active;
        let tab = Tab::Image(Box::new(ImageTab::loading(path.clone(), Zoom::Fit)));
        self.replace_tab(i, tab, None);
        self.start_image_job(path, None, None);
        self.ui.focus = Focus::Editor;
        self.needs_redraw = true;
    }

    /// A command while the active tab is an image: the zoom commands, arrows (and Page Up /
    /// Down) pan, Home resets the pan. Every other editor command does nothing there. False when
    /// the active tab isn't an image.
    pub(super) fn image_command(&mut self, cmd: Command) -> bool {
        let Some(t) = self.group_mut().active_image_mut() else {
            return false;
        };
        match cmd {
            Command::ImageZoomIn => t.zoom_in(),
            Command::ImageZoomOut => t.zoom_out(),
            Command::ImageZoomFit => t.fit(),
            Command::ImageActualSize => t.actual_size(),
            Command::Move { motion, .. } => {
                let page = t.viewport.1 as f32 * 0.9;
                let step = (KEY_PAN.0 * t.cell.0 as f32, KEY_PAN.1 * t.cell.1 as f32);
                match motion {
                    Motion::Left => t.pan_by(-step.0, 0.0),
                    Motion::Right => t.pan_by(step.0, 0.0),
                    Motion::Up => t.pan_by(0.0, -step.1),
                    Motion::Down => t.pan_by(0.0, step.1),
                    Motion::PageUp => t.pan_by(0.0, -page),
                    Motion::PageDown => t.pan_by(0.0, page),
                    Motion::LineStart => t.reset_pan(),
                    _ => {}
                }
            }
            _ => tracing::debug!(command = %cmd.name(), "not in an image view"),
        }
        self.needs_redraw = true;
        true
    }

    /// Cmd+C on an image tab: the file's path (the picture itself on the clipboard is deferred).
    /// False when the active tab isn't an image.
    pub(super) fn image_copy(&mut self) -> bool {
        let Some(t) = self.group().active_image() else {
            return false;
        };
        let text = t.path.display().to_string();
        self.clipboard.write(Copied {
            text,
            whole_line: false,
            pieces: Vec::new(),
        });
        true
    }
}
