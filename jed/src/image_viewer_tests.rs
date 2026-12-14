//! Image viewer (image_viewer-a): an image file opened from the explorer, quick open, a location or
//! back / forward shows in a read-only image tab (sniffed by its bytes, whatever its name) with
//! `W × H`, the format, the file size and the zoom in the status bar; a file that claims a format but
//! doesn't decode opens as hex with a notice; one past the limits says "image too large";
//! `Command::all()` edits nothing there; Copy copies the path and Cut does nothing; the zoom
//! commands and the arrows change the status bar and the pan; a change on disk reloads the picture
//! and a deleted file is marked; Split Right shares the frame; a session restores path and zoom (a
//! vanished file is dropped, one that no longer decodes opens as hex); Reopen as Hex / as Image;
//! the half blocks drawn (transparent pixels over the checkerboard). The core's unit tests are in
//! `image_tab.rs`, the half-block downscale's in `ui/image.rs`. image_viewer-b adds the kitty path
//! forced on: one transmission, placeholders with the id colour, nothing re-sent unchanged, re-sent
//! on zoom or cell size, deleted on close, covered by a popup; the bytes' tests are in
//! `ui/kitty.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers as M};
use image::{Rgba, RgbaImage};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::app::{App, Focus};
use crate::command::{Command, Motion};
use crate::milestone10_tests::dirs;
use crate::workspace::Workspace;
use crate::workspace::trust::TrustStore;

fn png(path: &Path, w: u32, h: u32, pixel: [u8; 4]) {
    RgbaImage::from_pixel(w, h, Rgba(pixel)).save(path).unwrap();
}

fn new_app(root: &Path, state: &Path, watch: bool, sessions: bool) -> App {
    let mut app = App::new(
        Workspace::load(root.to_path_buf()),
        TrustStore::load(state.join("trust.toml")),
        None,
        true,
    );
    if watch {
        app.enable_file_watching();
    }
    if sessions {
        app.state_dir = Some(state.to_path_buf());
    }
    app.test_start();
    app.ui.side_visible = false;
    app.ui.focus = Focus::Editor;
    app
}

/// A workspace with `red.png` (8 × 4), `mystery.txt` (a PNG by its bytes), `big.png` (400 × 300),
/// `notes.txt`, an app on it.
async fn image_app(watch: bool) -> (tempfile::TempDir, PathBuf, PathBuf, App) {
    let (dir, root, state) = dirs();
    png(&root.join("red.png"), 8, 4, [255, 0, 0, 255]);
    png(&root.join("big.png"), 400, 300, [0, 128, 255, 255]);
    fs::copy(root.join("red.png"), root.join("mystery.txt")).unwrap();
    fs::write(root.join("notes.txt"), "hello\n").unwrap();
    let app = new_app(&root, &state, watch, false);
    (dir, root, state, app)
}

fn draw(app: &mut App, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| crate::ui::render(f, app)).unwrap();
    term
}

fn status(term: &Terminal<TestBackend>) -> String {
    let buf = term.backend().buffer();
    let y = buf.area.height - 1;
    (0..buf.area.width)
        .map(|x| buf[(x, y)].symbol())
        .collect::<String>()
        .trim_end()
        .to_string()
}

async fn open_image(app: &mut App, path: &Path) {
    app.test_open_file(path.to_path_buf());
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.path == path && i.frame.is_some()))
            .await,
        "{} decoded",
        path.display()
    );
}

fn image(app: &App) -> &crate::image_tab::ImageTab {
    app.active_image().expect("an image tab")
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_opens_from_the_explorer_and_quick_open_with_the_status_bar() {
    let (_d, root, _s, mut app) = image_app(false).await;
    let red = root.join("red.png");
    app.test_execute(Command::FocusExplorer);
    assert!(app.settle(|a| a.explorer.find(&red).is_some()).await, "root listed");
    app.explorer.selected = Some(red.clone());
    app.press(KeyCode::Enter, M::NONE);
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.frame.is_some()))
            .await
    );
    assert_eq!(image(&app).pixels(), Some((8, 4)));
    assert!(app.active_buffer().is_none(), "no text buffer behind it");
    let size = fs::metadata(&red).unwrap().len();
    let term = draw(&mut app, 100, 24);
    let bar = status(&term);
    assert!(bar.contains("8 × 4  PNG"), "{bar}");
    assert!(bar.contains(&format!("{size} B  Fit (100%)")), "{bar}");
    assert!(bar.contains("red.png [read-only]"), "{bar}");

    // A PNG named .txt is an image; quick open finds it.
    app.test_execute(Command::QuickOpen);
    app.type_text("mystery");
    assert!(
        app.settle(|a| a
            .palette
            .as_ref()
            .is_some_and(|p| p.rows.first().is_some_and(|r| r.label == "mystery.txt")))
            .await
    );
    app.press(KeyCode::Enter, M::NONE);
    assert!(
        app.settle(|a| a
            .active_image()
            .is_some_and(|i| i.name() == "mystery.txt" && i.frame.is_some()))
            .await,
        "sniffed by its bytes"
    );
    assert_eq!(app.group().tabs.len(), 2);
    // Opening the first again shows its tab.
    app.test_open_file(red.clone());
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.name() == "red.png"))
            .await
    );
    assert_eq!(app.group().tabs.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_corrupt_png_opens_as_hex_with_a_notice() {
    let (_d, root, _s, mut app) = image_app(false).await;
    let mut bytes = fs::read(root.join("red.png")).unwrap();
    bytes.truncate(bytes.len() - 20);
    fs::write(root.join("bad.png"), bytes).unwrap();
    app.test_open_file(root.join("bad.png"));
    assert!(app.settle(|a| a.active_hex().is_some()).await, "the hex tab");
    assert!(app.active_image().is_none());
    assert_eq!(app.group().tabs.len(), 1, "the image tab was replaced");
    let msg = app.message.as_ref().expect("a notice").text.clone();
    assert!(msg.contains("bad.png") && msg.contains("can't decode"), "{msg}");

    // Random bytes named .png are not an image at all: plain hex.
    fs::write(
        root.join("noise.png"),
        (0..300u32).map(|i| (i * 37 % 251) as u8).collect::<Vec<_>>(),
    )
    .unwrap();
    app.test_open_file(root.join("noise.png"));
    assert!(
        app.settle(|a| a.active_hex().is_some_and(|h| h.name() == "noise.png"))
            .await
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_picture_past_the_limits_says_so() {
    let (_d, root, _s, mut app) = image_app(false).await;
    png(&root.join("strip.png"), 20000, 100, [1, 2, 3, 255]);
    app.test_open_file(root.join("strip.png"));
    assert!(
        app.settle(|a| a
            .active_image()
            .is_some_and(|i| matches!(i.state, crate::image_tab::State::TooLarge { .. })))
            .await
    );
    let term = draw(&mut app, 100, 24);
    let all: String = (0..24)
        .map(|y| {
            (0..100)
                .map(|x| term.backend().buffer()[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("image too large (20000 × 100)"), "{all}");
    assert!(status(&term).contains("image too large (20000 × 100)"));
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_editor_commands_on_an_image_tab_do_nothing() {
    let (_d, root, _s, mut app) = image_app(false).await;
    let path = root.join("red.png");
    let before = fs::read(&path).unwrap();
    open_image(&mut app, &path).await;
    let skip = |c: &Command| {
        matches!(
            c,
            Command::Quit
                | Command::CloseTab
                | Command::CloseOtherTabs
                | Command::CloseAllTabs
                | Command::CloseSavedTabs
                | Command::OpenTab(_)
                | Command::NextTab
                | Command::PrevTab
                | Command::MoveTabToNextGroup
                | Command::MoveTabToPreviousGroup
                | Command::MoveTabLeft
                | Command::MoveTabRight
                | Command::OpenUserSettings
                | Command::OpenWorkspaceSettings
                | Command::NewShell
                | Command::OpenLogFile
                | Command::Tools(_)
                // They swap the tab itself (tested below).
                | Command::ReopenAsHex
                | Command::ReopenAsText
        )
    };
    for c in Command::all().into_iter().filter(|c| !skip(c)) {
        app.test_execute(c);
        app.prompt = None;
        app.palette = None;
        while app.groups.len() > 1 {
            app.test_execute(Command::FocusGroup(2));
            app.test_execute(Command::CloseTab);
        }
        // A command may have opened another tab (a new file, a panel): back to the image.
        let i = app
            .group()
            .find_image(&path)
            .unwrap_or_else(|| panic!("{c:?} closed the image tab"));
        app.group_mut().active = i;
        app.test_execute(Command::FocusGroup(1));
        draw(&mut app, 100, 24);
    }
    app.type_text("abc");
    app.press(KeyCode::Enter, M::NONE);
    app.handle_test_event(crossterm::event::Event::Paste("pasted".into()));
    assert_eq!(fs::read(&path).unwrap(), before, "the file untouched");
    assert!(app.buffers.iter().all(|(_, b)| !b.is_dirty()));
    assert!(app.active_image().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_copy_copies_the_path_and_cut_does_nothing() {
    let (_d, root, _s, mut app) = image_app(false).await;
    let path = root.join("red.png");
    let before = fs::read(&path).unwrap();
    open_image(&mut app, &path).await;
    app.test_execute(Command::Copy);
    let copied = path.display().to_string();
    assert_eq!(app.clipboard.read().unwrap(), copied);
    app.test_execute(Command::Cut);
    assert_eq!(app.clipboard.read().unwrap(), copied, "cut copied nothing else");
    assert_eq!(fs::read(&path).unwrap(), before, "the file untouched");
    assert!(app.group().find_image(&path).is_some(), "the tab still open");
    assert!(app.active_image().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_zoom_commands_and_arrows_follow_in_the_status_bar() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("big.png")).await;
    // 400 × 300 in a view of about 98 columns × 2 · 21 rows.
    let term = draw(&mut app, 100, 24);
    let fit = status(&term);
    assert!(fit.contains("400 × 300  PNG") && fit.contains("Fit ("), "{fit}");
    assert!(!fit.contains("Fit (100%)"), "fit shrinks a big picture: {fit}");
    app.test_execute(Command::ImageActualSize);
    assert!(status(&draw(&mut app, 100, 24)).ends_with("100%"));
    app.test_execute(Command::ImageZoomIn);
    assert!(status(&draw(&mut app, 100, 24)).ends_with("200%"));
    app.test_execute(Command::ImageZoomOut);
    app.test_execute(Command::ImageZoomOut);
    assert!(status(&draw(&mut app, 100, 24)).ends_with("50%"));
    app.test_execute(Command::ImageZoomFit);
    assert!(status(&draw(&mut app, 100, 24)).contains("Fit ("));

    // At 200 % the picture is bigger than the view: arrows pan, Home resets.
    app.test_execute(Command::ImageActualSize);
    app.test_execute(Command::ImageZoomIn);
    draw(&mut app, 100, 24);
    app.test_execute(Command::Move {
        motion: Motion::Right,
        select: false,
    });
    app.test_execute(Command::Move {
        motion: Motion::Down,
        select: false,
    });
    let (px, py) = image(&app).pan;
    assert!(px > 0.0 && py > 0.0, "{px} {py}");
    app.test_execute(Command::Move {
        motion: Motion::LineStart,
        select: false,
    });
    assert_eq!(image(&app).pan, (0.0, 0.0));
    // Panning stops at the picture's edge.
    for _ in 0..500 {
        app.test_execute(Command::Move {
            motion: Motion::Right,
            select: false,
        });
    }
    let (limit, _) = image(&app).pan_limit();
    assert_eq!(image(&app).pan.0, limit);
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_change_on_disk_reloads_and_a_deletion_is_marked() {
    let (_d, root, _s, mut app) = image_app(true).await;
    let path = root.join("red.png");
    open_image(&mut app, &path).await;
    app.test_execute(Command::ImageActualSize);
    png(&path, 16, 10, [0, 255, 0, 255]);
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.pixels() == Some((16, 10))))
            .await,
        "reloaded"
    );
    assert_eq!(image(&app).zoom, crate::image_tab::Zoom::Scale(1.0), "the zoom stays");
    assert!(status(&draw(&mut app, 100, 24)).contains("16 × 10  PNG"));
    fs::remove_file(&path).unwrap();
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.deleted)).await,
        "marked deleted"
    );
    assert!(image(&app).frame.is_some(), "the last picture stays");
    assert!(status(&draw(&mut app, 100, 24)).contains("[deleted]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_split_right_shares_the_frame_with_its_own_view_state() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("big.png")).await;
    app.test_execute(Command::SplitRight);
    assert_eq!(app.groups.len(), 2);
    let copy = image(&app);
    let first = app.groups.ids()[0];
    let original = app.groups.get(first).unwrap().active_image().unwrap();
    assert!(Arc::ptr_eq(
        copy.frame.as_ref().unwrap(),
        original.frame.as_ref().unwrap()
    ));
    assert_ne!(copy.id, original.id);
    app.test_execute(Command::ImageActualSize);
    assert_eq!(image(&app).zoom, crate::image_tab::Zoom::Scale(1.0));
    assert_eq!(
        app.groups.get(first).unwrap().active_image().unwrap().zoom,
        crate::image_tab::Zoom::Fit,
        "the other tab's zoom is its own"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_reopen_as_hex_and_as_image() {
    let (_d, root, _s, mut app) = image_app(false).await;
    let path = root.join("red.png");
    open_image(&mut app, &path).await;
    app.test_execute(Command::ReopenAsHex);
    assert!(app.settle(|a| a.active_hex().is_some()).await, "hex in place");
    assert!(app.active_image().is_none());
    assert_eq!(app.group().tabs.len(), 1);
    app.test_execute(Command::ReopenAsImage);
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.frame.is_some()))
            .await
    );
    assert!(app.group().active_hex().is_none());
    assert_eq!(app.group().tabs.len(), 1);
    // A file that isn't an image goes back to hex, with a notice.
    app.test_execute(Command::ReopenAsHex);
    assert!(app.settle(|a| a.active_hex().is_some()).await);
    fs::write(root.join("red.png"), b"\x00\x01plain bytes").unwrap();
    app.test_execute(Command::ReopenAsImage);
    assert!(
        app.settle(|a| a.active_hex().is_some() && a.message.is_some()).await,
        "back to hex"
    );
    assert_eq!(app.group().tabs.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_back_and_forward_return_to_the_image_tab() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("red.png")).await;
    app.test_open_file(root.join("notes.txt"));
    assert!(
        app.settle(|a| a.active_buffer().is_some_and(|b| b.name() == "notes.txt"))
            .await
    );
    app.test_execute(Command::NavBack);
    assert!(app.settle(|a| a.active_image().is_some()).await, "back to the image");
    app.test_execute(Command::NavForward);
    assert!(app.settle(|a| a.active_buffer().is_some()).await, "forward to the text");
    // Its tab closed: back reopens it.
    app.test_execute(Command::NavBack);
    assert!(app.settle(|a| a.active_image().is_some()).await);
    app.test_execute(Command::CloseTab);
    app.test_execute(Command::NavForward);
    app.test_execute(Command::NavBack);
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.frame.is_some()))
            .await,
        "reopened"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_session_restores_the_path_and_zoom() {
    let (_d, root, state, app) = image_app(false).await;
    drop(app);
    let mut app = new_app(&root, &state, false, true);
    assert!(app.settle(|a| !a.session.loading()).await);
    open_image(&mut app, &root.join("big.png")).await;
    app.test_execute(Command::ImageActualSize);
    app.test_execute(Command::ImageZoomIn);
    app.test_open_file(root.join("red.png"));
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.name() == "red.png"))
            .await
    );
    app.test_execute(Command::Quit);
    app.shutdown().await;

    // red.png vanishes: its tab is dropped; big.png comes back at 200 %.
    fs::remove_file(root.join("red.png")).unwrap();
    let mut app = new_app(&root, &state, false, true);
    assert!(app.settle(|a| !a.session.loading() && a.session.restored == 1).await);
    assert!(
        app.settle(|a| a
            .group()
            .tabs
            .iter()
            .all(|t| t.image().is_none_or(|i| i.frame.is_some())))
            .await
    );
    assert_eq!(app.group().tabs.len(), 1);
    let i = image(&app);
    assert_eq!(i.name(), "big.png");
    assert_eq!(i.zoom, crate::image_tab::Zoom::Scale(2.0));
    assert_eq!(i.pixels(), Some((400, 300)));

    // One that no longer decodes reopens as hex.
    app.test_execute(Command::Quit);
    app.shutdown().await;
    fs::write(root.join("big.png"), b"\x00\x01not an image any more").unwrap();
    let mut app = new_app(&root, &state, false, true);
    assert!(app.settle(|a| a.active_hex().is_some()).await, "hex fallback");
    assert_eq!(app.group().tabs.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_draws_half_blocks_and_transparency_over_the_checkerboard() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("red.png")).await;
    let term = draw(&mut app, 100, 24);
    let rect = app.hits.group(app.groups.active).unwrap().text;
    let buf = term.backend().buffer();
    // 8 × 4 pixels = 8 columns × 2 rows of ▀, centred in the view.
    let mut cells = Vec::new();
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            if buf[(x, y)].symbol() == "▀" {
                cells.push((x, y));
            }
        }
    }
    assert_eq!(cells.len(), 8 * 2, "{cells:?}");
    let (x0, y0) = (
        cells.iter().map(|c| c.0).min().unwrap(),
        cells.iter().map(|c| c.1).min().unwrap(),
    );
    assert!(x0 > rect.x + 40 && y0 > rect.y + 5, "centred: {x0} {y0}");
    let cell = &buf[(x0, y0)];
    assert_eq!(cell.fg, cell.bg, "a solid picture: both halves the same colour");

    // A fully transparent PNG: the checkerboard's two greys, not the picture's colour.
    png(&root.join("clear.png"), 8, 4, [255, 0, 0, 0]);
    open_image(&mut app, &root.join("clear.png")).await;
    let term = draw(&mut app, 100, 24);
    let buf = term.backend().buffer();
    let mut colours = std::collections::HashSet::new();
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            if buf[(x, y)].symbol() == "▀" {
                colours.insert(format!("{:?}", buf[(x, y)].fg));
                colours.insert(format!("{:?}", buf[(x, y)].bg));
            }
        }
    }
    assert_eq!(colours.len(), 2, "two checkerboard greys: {colours:?}");
    assert!(!colours.contains(&format!("{:?}", cell.fg)), "not the picture's red");
}

/// The half blocks drawn at `app`'s current zoom: how many `▀` cells the group's text area has.
fn picture_cells(app: &mut App) -> usize {
    let term = draw(app, 100, 24);
    let rect = app.hits.group(app.groups.active).unwrap().text;
    let buf = term.backend().buffer();
    (rect.y..rect.y + rect.height)
        .flat_map(|y| (rect.x..rect.x + rect.width).map(move |x| (x, y)))
        .filter(|&c| buf[c].symbol() == "▀")
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_the_drawn_picture_follows_the_zoom() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("big.png")).await;
    let fit = picture_cells(&mut app);
    assert!(fit > 0, "the picture is drawn at fit");
    // 400 × 300 at 100 % is wider and taller than the view: it fills the text area.
    app.test_execute(Command::ImageActualSize);
    let actual = picture_cells(&mut app);
    assert!(actual > fit, "100 % fills more cells than fit: {actual} vs {fit}");
    // A zoom out shrinks it again (the cached raster is not reused across scales).
    app.test_execute(Command::ImageZoomOut);
    app.test_execute(Command::ImageZoomOut);
    app.test_execute(Command::ImageZoomOut);
    let small = picture_cells(&mut app);
    assert!(small < actual, "12 % is smaller than 100 %: {small} vs {actual}");
    app.test_execute(Command::ImageZoomFit);
    assert_eq!(picture_cells(&mut app), fit, "back at fit");
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_failed_reload_keeps_the_last_picture_and_warns_once() {
    let (_d, root, _s, mut app) = image_app(true).await;
    let path = root.join("red.png");
    open_image(&mut app, &path).await;
    let checked = app.disk.checked;
    fs::write(&path, b"\x89PNG\r\n\x1a\nnot really a png").unwrap();
    assert!(
        app.settle(|a| a.message.as_ref().is_some_and(|m| m.text.contains("can't decode")))
            .await,
        "warned"
    );
    assert!(app.active_hex().is_none(), "still an image tab");
    assert_eq!(image(&app).pixels(), Some((8, 4)), "the last picture stays");
    assert!(status(&draw(&mut app, 100, 24)).contains("8 × 4  PNG"));
    // The same bad file isn't decoded and warned about again at the next check.
    let warned = app.disk.checked;
    assert!(warned > checked);
    app.message = None;
    app.test_check_disk();
    assert!(app.settle(|a| a.disk.checked > warned).await, "checked again");
    assert!(app.message.is_none(), "no second warning");
    // A valid picture of another size is picked up.
    png(&path, 16, 10, [0, 255, 0, 255]);
    assert!(
        app.settle(|a| a.active_image().is_some_and(|i| i.pixels() == Some((16, 10))))
            .await,
        "reloaded"
    );
    assert!(status(&draw(&mut app, 100, 24)).contains("16 × 10  PNG"));
}

// image_viewer-b: the kitty graphics path (forced on; the start-up query's parsing is in
// `jtui::terminal`, the bytes' in `ui/kitty.rs`).

/// An app with graphics on and 8 × 16 px cells.
fn graphics_on(app: &mut App) {
    app.graphics.enabled = true;
    app.graphics.cell = (8, 16);
}

/// Draws a frame the way `App::redraw` does (the sweep and the transmission jobs after it) and
/// returns the bytes queued so far.
fn frame(app: &mut App, term: &mut Terminal<TestBackend>) -> String {
    app.needs_redraw = true;
    app.redraw(term).unwrap();
    String::from_utf8(std::mem::take(&mut app.graphics.out)).unwrap()
}

/// Draws, then waits for the transmission the frame asked for (built off the UI thread) and
/// returns it. Nothing wanted: a frame that queues nothing returns "" at once.
async fn transmission(app: &mut App, term: &mut Terminal<TestBackend>) -> String {
    let mut out = frame(app, term);
    if !app
        .settle(|a| !a.graphics.out.is_empty() || !a.graphics.building())
        .await
    {
        panic!("no transmission");
    }
    out.push_str(&String::from_utf8(std::mem::take(&mut app.graphics.out)).unwrap());
    out
}

/// The placeholder cells of the buffer (U+10EEEE first).
fn placeholders(term: &Terminal<TestBackend>) -> usize {
    let buf = term.backend().buffer();
    buf.content()
        .iter()
        .filter(|c| c.symbol().starts_with('\u{10EEEE}'))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_kitty_transmits_once_and_fills_placeholders() {
    let (_d, root, _s, mut app) = image_app(false).await;
    graphics_on(&mut app);
    open_image(&mut app, &root.join("red.png")).await;
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    // The frame itself sends nothing: the transmission is built off the UI thread.
    assert_eq!(frame(&mut app, &mut term), "");
    assert!(app.graphics.building());
    let first = transmission(&mut app, &mut term).await;
    let id = crate::ui::kitty::image_id(image(&app).id);
    assert_eq!(first.matches("\x1b_Ga=T,U=1,").count(), 1, "one transmission");
    assert!(
        first.contains(&format!("i={id},f=32,")),
        "{}",
        &first[..80.min(first.len())]
    );
    let rect = app.hits.group(app.groups.active).unwrap().text;
    // The pixel size is the cells' times 8 × 16, and the placeholders cover the text area.
    let want = format!(
        "s={},v={},c={},r={},",
        rect.width as u32 * 8,
        rect.height as u32 * 16,
        rect.width,
        rect.height
    );
    assert!(first.contains(&want), "{want} in {}", &first[..120.min(first.len())]);
    assert_eq!(placeholders(&term), rect.width as usize * rect.height as usize);
    let buf = term.backend().buffer();
    let cell = &buf[(rect.x + 2, rect.y + 1)];
    assert_eq!(cell.symbol(), crate::ui::kitty::placeholder(1, 2));
    assert_eq!(
        cell.fg,
        crate::theme::pixel((id >> 16) as u8, (id >> 8) as u8, id as u8, true),
        "the image id is the foreground colour"
    );
    assert!(app.graphics.has_images());
    // Nothing changed: nothing is sent again.
    assert_eq!(frame(&mut app, &mut term), "");
    // Zooming changes the picture: sent again, the same id.
    app.test_execute(Command::ImageZoomIn);
    let again = transmission(&mut app, &mut term).await;
    assert_eq!(again.matches("\x1b_Ga=T,U=1,").count(), 1, "re-sent after a zoom");
    assert!(again.contains(&format!("i={id},")));
    // A new cell size is a change too.
    app.graphics.cell = (10, 20);
    assert_eq!(
        transmission(&mut app, &mut term)
            .await
            .matches("\x1b_Ga=T,U=1,")
            .count(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_kitty_closing_the_tab_deletes_the_image() {
    let (_d, root, _s, mut app) = image_app(false).await;
    graphics_on(&mut app);
    open_image(&mut app, &root.join("red.png")).await;
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    assert!(transmission(&mut app, &mut term).await.contains("a=T"));
    let id = crate::ui::kitty::image_id(image(&app).id);
    app.test_execute(Command::CloseTab);
    let out = frame(&mut app, &mut term);
    assert!(out.contains(&format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")), "{out:?}");
    assert!(!app.graphics.has_images());
    assert_eq!(placeholders(&term), 0);
    assert_eq!(frame(&mut app, &mut term), "", "deleted once");
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_kitty_a_popup_replaces_the_placeholders_under_it() {
    let (_d, root, _s, mut app) = image_app(false).await;
    graphics_on(&mut app);
    open_image(&mut app, &root.join("red.png")).await;
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    transmission(&mut app, &mut term).await;
    let full = placeholders(&term);
    app.test_execute(Command::ShowCommands);
    let out = frame(&mut app, &mut term);
    assert_eq!(out, "", "the picture isn't sent again for a popup");
    assert!(placeholders(&term) < full, "the palette hides part of the picture");
    app.press(KeyCode::Esc, M::NONE);
    frame(&mut app, &mut term);
    assert_eq!(placeholders(&term), full, "and it comes back");
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_without_graphics_nothing_is_queued() {
    let (_d, root, _s, mut app) = image_app(false).await;
    open_image(&mut app, &root.join("red.png")).await;
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    assert_eq!(frame(&mut app, &mut term), "");
    assert_eq!(placeholders(&term), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_a_reload_failing_without_metadata_warns_once() {
    use crate::image_tab::Outcome;
    let (_d, root, _s, mut app) = image_app(false).await;
    let red = root.join("red.png");
    open_image(&mut app, &red).await;
    let denied = || Outcome::Failed {
        error: "permission denied".into(),
        seen: None,
    };
    app.image_decoded(red.clone(), denied());
    assert!(
        app.message
            .as_ref()
            .is_some_and(|m| m.text.contains("permission denied"))
    );
    assert!(image(&app).frame.is_some(), "the picture stays");
    app.message = None;
    app.image_decoded(red.clone(), denied());
    assert!(app.message.is_none(), "the same failure isn't warned about again");
    // A good decode clears it: the next failure warns.
    app.image_decoded(
        red.clone(),
        Outcome::Image {
            frame: Arc::new(RgbaImage::from_pixel(8, 4, Rgba([1, 2, 3, 255]))),
            format: image::ImageFormat::Png,
            size: 1,
            mtime: None,
        },
    );
    app.image_decoded(red, denied());
    assert!(app.message.is_some(), "warns again after a success");
}

/// Opens `big.png` (400 × 300) at 400 %, draws, presses Right then Down once, and returns the
/// pan in image pixels.
async fn arrow_pan(graphics: Option<(u32, u32)>) -> (f32, f32) {
    let (_d, root, _s, mut app) = image_app(false).await;
    if let Some(cell) = graphics {
        graphics_on(&mut app);
        app.graphics.cell = cell;
    }
    open_image(&mut app, &root.join("big.png")).await;
    app.test_execute(Command::ImageActualSize);
    app.test_execute(Command::ImageZoomIn);
    app.test_execute(Command::ImageZoomIn);
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    frame(&mut app, &mut term);
    assert_eq!(image(&app).scale(), 4.0);
    app.test_execute(Command::Move {
        motion: Motion::Right,
        select: false,
    });
    app.test_execute(Command::Move {
        motion: Motion::Down,
        select: false,
    });
    image(&app).pan
}

#[tokio::test(flavor = "multi_thread")]
async fn image_viewer_an_arrow_pans_four_columns_and_two_rows_of_cells() {
    // Half blocks: a cell is 1 × 2 pixels: 4 and 4 screen pixels, at 400 %: 1 image pixel each.
    assert_eq!(arrow_pan(None).await, (1.0, 1.0));
    // Kitty with 9 × 18 pixel cells: 36 and 36 screen pixels: 9 image pixels each.
    assert_eq!(arrow_pan(Some((9, 18))).await, (9.0, 9.0));
}
