//! The editor's popups (hover, completion list, code actions, the quick diff peek and the tab
//! tooltip) as native gpui elements: the app's content (`jed::gui::HoverContent`, `ListContent`,
//! `PeekContent`) laid out at the UI font's size (the hover and the completion list in the
//! editor's monospace font, as in VS Code; the rest in the UI font) and sized/placed here from its model anchor (a
//! `ByteIdx`'s cell in a group's editor area, a peek's line, a tab's pixel bounds), sizes from
//! `style.rs`. Each element resolves its own presses to the `MouseTarget` the TUI's hit map
//! gives (`Hover`, `Completion`, `CodeActions`, `QuickDiff`) and sends it through
//! `App::mouse_on`, its release too (unless it ends a drag, so the text under it doesn't take
//! it); a move over it sends the popup's target (so a mouse-rest hover stays open while the
//! pointer is on it) and the wheel scrolls it. The hover's lines wrap at its box's width:
//! `hover_rows` tells `App::fill_popups` how many rows each takes, and the hover scrolls by those
//! rows, each `UI_ROW_H` tall. The lightbulb stays a painted glyph in the editor (its gutter
//! cells are the core's, hit-tested by `Frame`).

use gpui::{
    AnyElement, Bounds, Entity, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    SharedString, Styled, StyledText, TextRun, anchored, div, point, px,
};
use jed::gui::{
    Chrome, EditorPopups, HoverContent, HoverLine, ListContent, MouseTarget, PEEK_CLOSE, PEEK_STAGE, PeekContent,
    PeekPart, PopupRun, Theme,
};

use crate::editor::{GroupGeom, Metrics, scroll_lines};
use crate::overlay::{Piece, Pieces, Ui, box_height, record, record_box};
use crate::root::Root;
use crate::side::{colors, painted};
use crate::style;

/// A popup's width: `max` at most, else the group's `area_w` less `POPUP_EDGE`, at least `min`.
fn popup_width(max: f32, min: f32, area_w: Pixels) -> Pixels {
    px(max).min((area_w - px(style::POPUP_EDGE)).max(px(min)))
}

/// The hover's width in a group `area_w` wide.
fn hover_width(area_w: Pixels) -> Pixels {
    popup_width(style::HOVER_MAX_W, style::POPUP_MIN_W, area_w)
}

/// The width the hover's lines wrap to in a group `area_w` wide (inside its padding and border).
pub fn hover_text_width(area_w: Pixels) -> Pixels {
    hover_width(area_w) - px(2. * (style::BOX_PAD + style::BOX_BORDER))
}

/// How many rows a hover line's `text` wraps into at `width` in the monospace `mono` at the UI
/// size (bold for a heading), as the hover's `StyledText` wraps it: what `App::fill_popups`
/// scrolls the hover by.
pub fn hover_rows(
    system: &gpui::WindowTextSystem,
    ui: &Ui,
    mono: &gpui::Font,
    text: &str,
    heading: bool,
    width: Pixels,
) -> usize {
    if text.is_empty() {
        return 1;
    }
    let font = if heading { mono.clone().bold() } else { mono.clone() };
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system
        .shape_text(SharedString::from(text.to_string()), ui.size, &[run], Some(width), None)
        .map_or(1, |lines| {
            lines
                .iter()
                .map(|l| l.wrap_boundaries().len() + 1)
                .sum::<usize>()
                .max(1)
        })
}

/// A run's colour: its theme key patched over the popup's chrome, else the chrome's text.
fn key_color(theme: &Theme, chrome: &Chrome, key: Option<&str>, fallback: Hsla) -> Hsla {
    match key {
        Some(k) => colors(theme, &[chrome.background, chrome.foreground, k]).0,
        None => fallback,
    }
}

/// A box's colours: text, fill and border, from its chrome's keys.
fn box_colors(theme: &Theme, chrome: &Chrome) -> (Hsla, Option<Hsla>, Hsla) {
    let (fg, bg) = colors(theme, &[chrome.background, chrome.foreground]);
    let border = colors(theme, &[chrome.background, chrome.foreground, chrome.border]).0;
    (fg, bg, border)
}

/// A popup box is opaque to the pointer: a press on its padding is the popup's, and a right or
/// middle press does not reach the editor under it (the TUI's hit map swallows them).
pub(crate) fn opaque(el: gpui::Div) -> gpui::Div {
    el.occlude()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
}

/// A press on `target` from the popup element.
fn press(root: Entity<Root>, target: MouseTarget) -> impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) {
    move |ev, _w, cx| {
        let root = root.clone();
        let target = target.clone();
        root.update(cx, |root, cx| {
            root.popup_press(target, ev.click_count as u8, cx);
        });
        cx.stop_propagation();
    }
}

/// A release over `target` from the popup element: the popup's, unless it ends a drag.
fn released(
    root: Entity<Root>,
    target: MouseTarget,
) -> impl Fn(&gpui::MouseUpEvent, &mut gpui::Window, &mut gpui::App) {
    move |_ev, _w, cx| {
        let root = root.clone();
        let target = target.clone();
        if root.update(cx, |root, cx| root.popup_release(target, cx)) {
            cx.stop_propagation();
        }
    }
}

/// The pointer moving over `target` from the popup element: the popup is the target under it
/// (the TUI's hit map), so a mouse-rest hover stays open while the pointer is on it.
fn moved(root: Entity<Root>, target: MouseTarget) -> impl Fn(&gpui::MouseMoveEvent, &mut gpui::Window, &mut gpui::App) {
    move |_ev, _w, cx| {
        let root = root.clone();
        let target = target.clone();
        root.update(cx, |root, cx| root.popup_move(target, cx));
        cx.stop_propagation();
    }
}

/// The wheel over `target` from the popup element.
fn wheel(
    root: Entity<Root>,
    target: MouseTarget,
    advance: Pixels,
    line: Pixels,
) -> impl Fn(&gpui::ScrollEvent, &mut gpui::Window, &mut gpui::App) {
    move |ev, _w, cx| {
        let root = root.clone();
        let target = target.clone();
        root.update(cx, |root, cx| {
            let (dx, dy) = scroll_lines(ev.delta, advance, line, root.app.settings.mouse_wheel_scroll_lines);
            root.popup_wheel(target, dx, dy, cx)
        });
        cx.stop_propagation();
    }
}

/// The `top` (the box's top, or its bottom when `above`) for a `height`-tall box anchored at the
/// row `at`: below at `at + line`, above at `at`, else the roomier side, clamped into `area`.
pub(crate) fn place_vertical(at: Pixels, line: Pixels, height: Pixels, area: Bounds<Pixels>) -> (Pixels, bool) {
    let (top, bottom) = (area.origin.y, area.origin.y + area.size.height);
    if at + line + height <= bottom {
        (at + line, false)
    } else if at - height >= top {
        (at, true)
    } else if bottom - (at + line) >= at - top {
        ((bottom - height).max(top), false)
    } else {
        // Above, the box's bottom: at the area's top plus its height, so the box starts at the
        // area's top rather than spilling above the content (it may spill below only if it is
        // taller than the area).
        (top + height, true)
    }
}

/// A box at `(x, top)` or, when `above`, its bottom at `top` (`parent_height` is the container's
/// height), with its width clamped to the group's `clamp` area.
fn placed(
    mut b: gpui::Div,
    x: Pixels,
    top: Pixels,
    above: bool,
    width: Pixels,
    clamp: Bounds<Pixels>,
    parent_height: Pixels,
) -> gpui::Div {
    b = b.absolute();
    let right = (clamp.origin.x + clamp.size.width - width).max(clamp.origin.x);
    let x = x.max(clamp.origin.x).min(right);
    if above {
        b.left(x).bottom(parent_height - top)
    } else {
        b.left(x).top(top)
    }
}

/// A popup box in `font` at the UI size: `width` wide, its fill, border and padding, a column of rows
/// `gap` apart, opaque to the pointer. It does not clip (its rows clip themselves and it is as
/// tall as they are): gpui hit-tests a clipping box inside its border, and a press on the border
/// must be the popup's too.
fn popup_box(
    ui: &Ui,
    font: &gpui::Font,
    colors: (Hsla, Option<Hsla>),
    border: Hsla,
    width: Pixels,
    gap: f32,
) -> gpui::Div {
    opaque(painted(
        div()
            .w(width)
            .rounded(px(style::BOX_RADIUS))
            .border_1()
            .border_color(border)
            .flex()
            .flex_col()
            .p(px(style::BOX_PAD))
            .gap(px(gap)),
        colors,
    ))
    .font(font.clone())
    .text_size(ui.size)
    .line_height(ui.line_height)
}

/// The "…" row marking rows cut above or below.
fn ellipsis(row_h: Pixels, color: Hsla) -> gpui::Div {
    div().h(row_h).flex().items_center().text_color(color).child("…")
}

/// The popup elements over the editor element whose top left is `origin` and whose bounds is
/// `bounds`; `ui` is `Ui::popup`, `metrics` maps the anchor cells to pixels.
#[allow(clippy::too_many_arguments)]
pub fn elements(
    theme: &Theme,
    popups: &EditorPopups,
    // The groups the editor element laid out, borrowed (this runs every frame).
    groups: &[&GroupGeom],
    ui: &Ui,
    metrics: &Metrics,
    root: Entity<Root>,
    pieces: &Pieces,
    origin: Point<Pixels>,
    bounds: Bounds<Pixels>,
    tabs_at_bottom: bool,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    // The anchor cell in pixels, moved with the text (`GroupGeom::row_shift`: the offset and an
    // animation's distance left); `None` once its row has scrolled off the rows' area, partly
    // hidden at the top included (the popup closes with its anchor, as the terminal's does).
    let anchor = |g: &GroupGeom, cell: (u16, u16)| {
        let top = g.editor_origin.y;
        let y = top + metrics.line_height * (f32::from(cell.1) + g.row_shift);
        let bottom = top + metrics.line_height * f32::from(g.editor.height);
        (y >= top - px(0.5) && y < bottom)
            .then(|| Point::new(g.editor_origin.x + metrics.advance * f32::from(cell.0), y) - origin)
    };
    let area_of = |g: &GroupGeom| Bounds::new(g.rect.origin - origin, g.rect.size);
    let row_h = ui.row();
    if let Some(h) = &popups.hover
        && let Some(g) = groups.iter().find(|g| g.id == h.group)
        && let Some(at) = anchor(g, h.cell)
    {
        let area = area_of(g);
        let content = &h.content;
        let width = hover_width(g.rect.size.width);
        let (fg, bg, border) = box_colors(theme, &content.chrome);
        let marks = usize::from(content.more_above) + usize::from(content.more_below);
        let height = box_height(content.rows + marks, 0.);
        let (top, above) = place_vertical(at.y, metrics.line_height, height, area);
        // Every wrapped row is a box row tall, so the rows scroll by whole rows.
        let mut b = popup_box(ui, &metrics.font, (fg, bg), border, width, 0.).line_height(row_h);
        b = record_box(b, pieces, Piece::Hover);
        let target = MouseTarget::Hover { link: false };
        b = b.on_mouse_down(MouseButton::Left, press(root.clone(), target.clone()));
        b = b.on_mouse_up(MouseButton::Left, released(root.clone(), target.clone()));
        b = b.on_mouse_move(moved(root.clone(), target.clone()));
        b = b.on_scroll(wheel(root.clone(), target, ui.size, row_h));
        if content.more_above {
            b = b.child(ellipsis(row_h, border));
        }
        // The shown rows: the lines from the first one's `skip`th row, clipped to `rows`.
        let mut lines = div().relative().top(-(row_h * content.skip as f32)).flex().flex_col();
        for line in &content.lines {
            let mut row = hover_line(theme, &metrics.font, content, line, fg, row_h);
            if line.link {
                let link = MouseTarget::Hover { link: true };
                row = record(row, pieces, Piece::HoverLink)
                    .on_mouse_down(MouseButton::Left, press(root.clone(), link.clone()))
                    .on_mouse_move(moved(root.clone(), link));
            }
            lines = lines.child(row);
        }
        b = b.child(
            div()
                .flex_none()
                .h(row_h * content.rows as f32)
                .overflow_hidden()
                .child(lines),
        );
        if content.more_below {
            b = b.child(ellipsis(row_h, border));
        }
        out.push(placed(b, at.x, top, above, width, area, bounds.size.height).into_any_element());
    }
    // The signature help: the hover's box above its anchor, nothing to press or scroll.
    if let Some(h) = &popups.signature
        && let Some(g) = groups.iter().find(|g| g.id == h.group)
        && let Some(at) = anchor(g, h.cell)
    {
        let area = area_of(g);
        let content = &h.content;
        let width = hover_width(g.rect.size.width);
        let (fg, bg, border) = box_colors(theme, &content.chrome);
        let marks = usize::from(content.more_below);
        let height = box_height(content.rows + marks, 0.);
        let (top, above) = place_vertical(at.y, metrics.line_height, height, area);
        let mut b = popup_box(ui, &metrics.font, (fg, bg), border, width, 0.).line_height(row_h);
        let mut lines = div().flex().flex_col();
        for line in &content.lines {
            lines = lines.child(hover_line(theme, &metrics.font, content, line, fg, row_h));
        }
        b = b.child(
            div()
                .flex_none()
                .h(row_h * content.rows as f32)
                .overflow_hidden()
                .child(lines),
        );
        if content.more_below {
            b = b.child(ellipsis(row_h, border));
        }
        out.push(placed(b, at.x, top, above, width, area, bounds.size.height).into_any_element());
    }
    for (pop, completion) in [(&popups.completion, true), (&popups.code_actions, false)] {
        if let Some(c) = pop
            && let Some(g) = groups.iter().find(|g| g.id == c.group)
            && let Some(at) = anchor(g, c.cell)
        {
            out.push(list(
                theme,
                ui,
                &c.content,
                at,
                metrics,
                area_of(g),
                root.clone(),
                pieces,
                bounds.size.height,
                completion,
            ));
        }
    }
    if let Some(p) = &popups.peek
        && let Some(g) = groups.iter().find(|g| g.id == p.group)
        && let Some(at) = anchor(g, p.cell)
    {
        out.push(peek(
            theme,
            ui,
            &p.content,
            at,
            metrics,
            area_of(g),
            root.clone(),
            pieces,
            bounds.size.height,
        ));
    }
    if let Some(t) = &popups.tab_tip
        && let Some(g) = groups.iter().find(|g| g.id == t.group)
        && let Some(tab) = g.tabs.iter().find(|tab| tab.index == t.index)
    {
        let (fg, bg, _) = box_colors(theme, &jed::gui::HOVER);
        // Under the bar (above a bar at the bottom), from the tab's left, moved left to stay in
        // the window (in window pixels: `anchored` places it there).
        let y = if tabs_at_bottom {
            g.bar.origin.y - row_h
        } else {
            g.bar.origin.y + g.bar.size.height
        };
        let tip = painted(
            div()
                .px(px(style::BUTTON_PAD))
                .h(row_h)
                .flex()
                .items_center()
                .rounded(px(style::BOX_RADIUS))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(t.text.clone()),
            (fg, bg),
        )
        .font(ui.font.clone())
        .text_size(ui.size)
        .line_height(ui.line_height);
        let tip = record(tip, pieces, Piece::TabTip);
        out.push(
            anchored()
                .position(point(tab.bounds.origin.x, y))
                .snap_to_window()
                .child(tip)
                .into_any_element(),
        );
    }
    out
}

/// One hover line: a 1 px rule centred in its row, or its runs shaped in `mono`, wrapping to the
/// box's width in `row_h` rows.
fn hover_line(
    theme: &Theme,
    mono: &gpui::Font,
    content: &HoverContent,
    line: &HoverLine,
    fg: Hsla,
    row_h: Pixels,
) -> gpui::Div {
    if line.rule {
        let (_, _, border) = box_colors(theme, &content.chrome);
        return div()
            .h(row_h)
            .flex()
            .items_center()
            .child(div().h(px(1.)).w_full().bg(border));
    }
    let mut text = String::new();
    let mut runs = Vec::new();
    for run in &line.runs {
        let color = key_color(theme, &content.chrome, run.key, fg);
        let mut font = mono.clone();
        if matches!(
            run.key,
            Some("editorHoverWidget.heading" | "editorHoverWidget.highlightForeground")
        ) {
            font = font.bold();
        }
        text.push_str(&run.text);
        runs.push(TextRun {
            len: run.text.len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    div().w_full().child(StyledText::new(text).with_runs(runs))
}

/// A completion or code action list element.
#[allow(clippy::too_many_arguments)]
fn list(
    theme: &Theme,
    ui: &Ui,
    content: &ListContent,
    at: Point<Pixels>,
    metrics: &Metrics,
    area: Bounds<Pixels>,
    root: Entity<Root>,
    pieces: &Pieces,
    parent_height: Pixels,
    completion: bool,
) -> AnyElement {
    let width = popup_width(style::POPUP_MAX_W, style::LIST_MIN_W, area.size.width);
    let (fg, bg, border) = box_colors(theme, &content.chrome);
    let row_h = ui.row();
    let marks = usize::from(content.more_above) + usize::from(content.more_below);
    // A pixel wheel's partly scrolled first row: the model gave one more row below it.
    let shifted = content.frac > 0.;
    let shown = content.rows.len() - usize::from(shifted);
    let height = box_height(shown + marks, style::LIST_ROW_GAP);
    let (top, above) = place_vertical(at.y, metrics.line_height, height, area);
    let target = if completion {
        MouseTarget::Completion { row: None }
    } else {
        MouseTarget::CodeActions { row: None }
    };
    // The completion list in the editor's font (its labels are code), the code actions in the
    // UI font.
    let font = if completion { &metrics.font } else { &ui.font };
    let mut b = popup_box(ui, font, (fg, bg), border, width, style::LIST_ROW_GAP)
        .on_mouse_down(MouseButton::Left, press(root.clone(), target.clone()))
        .on_mouse_up(MouseButton::Left, released(root.clone(), target.clone()))
        .on_mouse_move(moved(root.clone(), target.clone()))
        .on_scroll(wheel(root.clone(), target, ui.size, ui.line_height));
    b = record_box(
        b,
        pieces,
        if completion {
            Piece::Completion
        } else {
            Piece::CodeActions
        },
    );
    if content.more_above {
        b = b.child(ellipsis(row_h, border));
    }
    let sel_bg = content
        .chrome
        .selected
        .and_then(|k| colors(theme, &[content.chrome.background, content.chrome.foreground, k]).1);
    let mut lines =
        crate::side::shifted_rows(content.frac, f32::from(row_h) + style::LIST_ROW_GAP).gap(px(style::LIST_ROW_GAP));
    for (r, row) in content.rows.iter().enumerate() {
        let mut line = div()
            .id(("popup-row", r))
            .h(row_h)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(style::PIECE_GAP))
            .px(px(style::ROW_PAD))
            .rounded(px(style::ROW_RADIUS))
            .whitespace_nowrap()
            .overflow_hidden();
        if row.selected
            && let Some(sel_bg) = sel_bg
        {
            line = line.bg(sel_bg);
        }
        if let Some(mark) = &row.mark {
            line = line.child(run_el(theme, &content.chrome, mark, fg));
        }
        // The label's runs (the filter's matches highlighted) shaped as one line of text.
        let mut text = String::new();
        let mut runs = Vec::new();
        for run in &row.runs {
            text.push_str(&run.text);
            runs.push(TextRun {
                len: run.text.len(),
                font: font.clone(),
                color: key_color(theme, &content.chrome, run.key, fg),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let index = content.top + r;
        let label = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(StyledText::new(text).with_runs(runs));
        let label_piece = if completion {
            Piece::CompletionLabel(index)
        } else {
            Piece::CodeActionLabel(index)
        };
        line = line.child(record(label, pieces, label_piece));
        if let Some(detail) = &row.detail {
            line = line.child(run_el(theme, &content.chrome, detail, fg));
        }
        let (target, piece) = if completion {
            (
                MouseTarget::Completion { row: Some(index) },
                Piece::CompletionRow(index),
            )
        } else {
            (
                MouseTarget::CodeActions { row: Some(index) },
                Piece::CodeActionRow(index),
            )
        };
        line = record(line, pieces, piece)
            .on_mouse_down(MouseButton::Left, press(root.clone(), target.clone()))
            .on_mouse_move(moved(root.clone(), target));
        lines = lines.child(line);
    }
    if shifted {
        let clip = row_h * shown as f32 + px(style::LIST_ROW_GAP * shown.saturating_sub(1) as f32);
        b = b.child(div().flex_none().w_full().h(clip).overflow_hidden().child(lines));
    } else {
        b = b.child(lines);
    }
    if content.more_below {
        b = b.child(ellipsis(row_h, border));
    }
    // Below, the box starts under the anchor's row; above, its bottom ends at the row's top.
    placed(b, at.x, top, above, width, area, parent_height).into_any_element()
}

/// One run as a styled, non-wrapping fragment.
fn run_el(theme: &Theme, chrome: &Chrome, run: &PopupRun, fg: Hsla) -> gpui::Div {
    let color = key_color(theme, chrome, run.key, fg);
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_color(color)
        .child(run.text.clone())
}

/// A peek title button: its label, pressing `part`.
fn peek_button(
    root: &Entity<Root>,
    id: &'static str,
    label: &'static str,
    part: PeekPart,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .px(px(style::BUTTON_PAD))
        .rounded(px(style::ROW_RADIUS))
        .child(label)
        .on_mouse_down(MouseButton::Left, press(root.clone(), MouseTarget::QuickDiff(part)))
        .on_mouse_move(moved(root.clone(), MouseTarget::QuickDiff(part)))
}

/// The gutter's quick diff peek element.
#[allow(clippy::too_many_arguments)]
fn peek(
    theme: &Theme,
    ui: &Ui,
    content: &PeekContent,
    at: Point<Pixels>,
    metrics: &Metrics,
    area: Bounds<Pixels>,
    root: Entity<Root>,
    pieces: &Pieces,
    parent_height: Pixels,
) -> AnyElement {
    let width = popup_width(style::PEEK_MAX_W, style::POPUP_MIN_W, area.size.width);
    let (fg, bg, border) = box_colors(theme, &content.chrome);
    let row_h = ui.row();
    let height = box_height(1 + content.rows.len() + usize::from(content.more), style::LIST_ROW_GAP);
    let (top, above) = place_vertical(at.y, metrics.line_height, height, area);
    let body = MouseTarget::QuickDiff(PeekPart::Body);
    let mut b = popup_box(ui, &ui.font, (fg, bg), border, width, style::LIST_ROW_GAP)
        .on_mouse_down(MouseButton::Left, press(root.clone(), body.clone()))
        .on_mouse_up(MouseButton::Left, released(root.clone(), body.clone()))
        .on_mouse_move(moved(root.clone(), body.clone()))
        .on_scroll(wheel(root.clone(), body, ui.size, ui.line_height));
    b = record_box(b, pieces, Piece::Peek);
    // The title row: what changed, the Stage button and the close button.
    let title = key_color(theme, &content.chrome, Some("quickDiff.title"), fg);
    let action = key_color(theme, &content.chrome, Some("quickDiff.action"), fg);
    let mut head = div()
        .h(row_h)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(style::PIECE_GAP));
    head = head.child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(title)
            .child(content.title.clone()),
    );
    let stage = peek_button(&root, "peek-stage", PEEK_STAGE, PeekPart::Stage).text_color(action);
    head = head.child(record(stage, pieces, Piece::PeekStage));
    let close = peek_button(&root, "peek-close", PEEK_CLOSE, PeekPart::Close);
    head = head.child(record(close, pieces, Piece::PeekClose));
    b = b.child(head);
    for (i, row) in content.rows.iter().enumerate() {
        let key = if row.added {
            "diffEditor.insertedLineBackground"
        } else {
            "diffEditor.removedLineBackground"
        };
        let bgc = colors(theme, &[content.chrome.background, content.chrome.foreground, key])
            .1
            .unwrap_or_default();
        let line = div()
            .id(("peek-row", i))
            .h(row_h)
            .w_full()
            .flex()
            .items_center()
            .px(px(style::ROW_PAD))
            .whitespace_nowrap()
            .overflow_hidden()
            .bg(bgc)
            .child(format!("{} {}", if row.added { '+' } else { '-' }, row.text))
            .on_mouse_down(
                MouseButton::Left,
                press(root.clone(), MouseTarget::QuickDiff(PeekPart::Body)),
            );
        b = b.child(line);
    }
    if content.more {
        b = b.child(ellipsis(row_h, border));
    }
    placed(b, at.x, top, above, width, area, parent_height).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_vertical_uses_the_side_with_room_and_clamps_inside() {
        let area = Bounds::new(Point::new(px(0.), px(100.)), gpui::size(px(200.), px(100.)));
        let line = px(20.);
        // Below: it fits under the anchor's row (the returned top is the box's top).
        assert_eq!(place_vertical(px(110.), line, px(30.), area), (px(130.), false));
        // Above: it fits above but not below (the returned top is the box's bottom).
        assert_eq!(place_vertical(px(180.), line, px(30.), area), (px(180.), true));
        // Neither fits; above has more room: the box's bottom is clamped to the area's top plus
        // its height, so the box never starts above the content.
        let tall = px(60.);
        let (bottom, above) = place_vertical(px(150.), line, tall, area);
        assert!(above);
        assert_eq!(bottom, px(160.), "the box starts at the area's top");
        assert!(bottom - tall >= area.origin.y, "never above the area");
        // Neither fits; below has more room: the box's top is clamped inside the area's bottom.
        let (top, above) = place_vertical(px(110.), line, px(80.), area);
        assert!(!above);
        assert_eq!(top, px(120.), "bottom - height");
        assert!(top >= area.origin.y && top + px(80.) <= area.origin.y + area.size.height);
    }
}
