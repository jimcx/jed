//! The editor as a gpui `Element`: it measures the font's cell, asks the `App` for the visible
//! rows (`group_layout`, the same row model the terminal UI paints) and paints them as quads and
//! shaped text on a fixed grid, then reports what it drew (`Frame`) back to the `Root` for the
//! mouse and the input method. Each run is shaped at its cell with a forced advance, so
//! proportional fallback glyphs and wide characters can't drift the grid.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, Font, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, SharedString,
    StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};
use jed::gui::jtui::style::{Mods, Rgb, Style};
use jed::gui::{
    CursorStyle, DiffRows, EditorGrid, EditorRows, GroupBarViews, GroupContent, HexRows, Rect, Run, SIDE_STEP, TabOp,
    TermRows, WHEEL_LINES, WorkspaceFrame, splash_items,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::root::{Pointer, Root};

/// The font's cell: what the grid is measured in.
#[derive(Clone)]
pub struct Metrics {
    pub font: Font,
    pub font_size: Pixels,
    /// The width of one cell (the advance of `m`).
    pub advance: Pixels,
    pub line_height: Pixels,
}

impl Metrics {
    /// Measures `font` at `size` points (`Root::editor_font` picks it). A degenerate measure
    /// falls back to a plausible cell, never zero.
    pub fn measure(window: &Window, font: Font, size: f32) -> Metrics {
        let font_size = px(size);
        let system = window.text_system();
        let id = system.resolve_font(&font);
        let advance = system.em_advance(id, font_size).unwrap_or(font_size * 0.6);
        let height = system.ascent(id, font_size) - system.descent(id, font_size);
        Metrics {
            font,
            font_size,
            advance: advance.max(px(1.)),
            line_height: height.ceil().max(font_size),
        }
    }

    /// The (columns, rows) that fit `bounds`, at least one each.
    pub fn cells(&self, bounds: Bounds<Pixels>) -> (usize, usize) {
        let cols = (bounds.size.width / self.advance).floor().max(1.) as usize;
        let rows = (bounds.size.height / self.line_height).floor().max(1.) as usize;
        (cols, rows)
    }
}

/// A gpui scroll delta as the core's fractional lines, `(columns, rows)`: a line delta is whole
/// notches (`WHEEL_LINES` rows, `SIDE_STEP` columns), pixels divide by the cell.
pub fn scroll_lines(delta: ScrollDelta, advance: Pixels, line_height: Pixels) -> (f32, f32) {
    match delta {
        ScrollDelta::Lines(l) => (l.x * SIDE_STEP as f32, l.y * WHEEL_LINES as f32),
        ScrollDelta::Pixels(p) => (p.x / advance, p.y / line_height),
    }
}

/// What the last paint laid out, kept by the `Root` to turn pixels into cells and cells into
/// pixels (clicks, drags, the input method's popup).
#[derive(Clone)]
pub struct Frame {
    /// The focused group's editor area.
    pub bounds: Bounds<Pixels>,
    pub metrics: Metrics,
    /// The focused group's editor grid.
    pub grid: EditorGrid,
    /// The primary cursor's cell in the text area.
    pub cursor: Option<(usize, usize)>,
    /// The workspace's top left (the whole element) and what it laid out: every group's bar and
    /// editor in cells from there.
    pub origin: Point<Pixels>,
    pub layout: WorkspaceFrame,
}

impl Frame {
    /// The cell under `p` counted from the workspace's top left; negative above or left of it.
    pub fn window_cell_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The cell (gutter included, from the focused editor's top left) under `p`; negative above
    /// or left of the area.
    pub fn cell_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.bounds.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The top left pixel of text-area cell (`col`, `row`).
    pub fn text_cell_origin(&self, col: usize, row: usize) -> Point<Pixels> {
        let m = &self.metrics;
        self.bounds.origin
            + point(
                m.advance * (self.grid.gutter_cols + col) as f32,
                m.line_height * row as f32,
            )
    }
}

/// The pixel bounds of cells `r` counted from `origin`.
pub(crate) fn cell_bounds(origin: Point<Pixels>, m: &Metrics, r: Rect) -> Bounds<Pixels> {
    Bounds::new(
        origin + point(m.advance * f32::from(r.x), m.line_height * f32::from(r.y)),
        size(m.advance * f32::from(r.width), m.line_height * f32::from(r.height)),
    )
}

/// The workspace's element: fills its parent, paints every group (tab bar, editor or splash),
/// the dividers and a tab drop's shade.
pub struct EditorElement {
    root: Entity<Root>,
}

impl EditorElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// Reports the pointer over the editor to the root, in cells: presses and the wheel inside
    /// the bounds, moves and the release anywhere (a drag leaves the window's edge).
    fn listen(&self, frame: &Frame, whole: Bounds<Pixels>, window: &mut Window) {
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            let what = match ev.button {
                MouseButton::Left => Pointer::Down,
                MouseButton::Right => Pointer::Right,
                MouseButton::Middle => Pointer::Middle,
                _ => return,
            };
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                root.update(cx, |r, cx| {
                    r.pointer(what, ev.position, ev.modifiers, ev.click_count as u8, window, cx)
                });
            }
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let dragging = ev.pressed_button == Some(MouseButton::Left);
            if dragging || whole.contains(&ev.position) {
                let kind = if dragging { Pointer::Drag } else { Pointer::Moved };
                root.update(cx, |r, cx| r.pointer(kind, ev.position, ev.modifiers, 0, window, cx));
            }
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                root.update(cx, |r, cx| {
                    r.pointer(Pointer::Up, ev.position, ev.modifiers, 0, window, cx)
                });
            }
        });
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &ScrollEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                // Positive is content moving down (scrolling up).
                let (dx, dy) = scroll_lines(ev.delta, f.metrics.advance, f.metrics.line_height);
                root.update(cx, |r, cx| r.wheel(dx, dy, ev.position, ev.modifiers, cx));
            }
        });
    }
}

/// One group as `prepaint` resolved it for `paint`.
struct LaidGroup {
    /// The editor area and its rows when the active tab is text.
    editor: Bounds<Pixels>,
    rows: Option<EditorRows>,
    /// A diff tab's rows (gui-i1), the cells' runs in the editor font.
    diff: Option<DiffRows>,
    /// A hex tab's rows (gui-i3), likewise.
    hex: Option<HexRows>,
    /// A shell tab's rows (gui-j1), likewise.
    shell: Option<TermRows>,
    /// A Markdown preview typeset (gui-i4) with its scroll and selection.
    md: Option<LaidMarkdown>,
    /// The tab bar's operations with their styles resolved.
    bar: Vec<(TabOp, Style)>,
    /// The splash's pieces with their styles (a group with no tabs).
    splash: Vec<(u16, u16, String, Style)>,
    shade: Option<Bounds<Pixels>>,
    /// The changed-on-disk banner over the editor (gui-i5), styles resolved.
    banner: Option<LaidBanner>,
    /// The group's scroll bars and marks column, as neutral cells (gui-k2).
    bars: Option<GroupBarViews>,
}

/// The banner's row of cells: its background, the icon, the message and the buttons.
struct LaidBanner {
    row: Rect,
    base: Style,
    icon: Style,
    button: Style,
    message: String,
    /// Each button's start column in the row and its label (padded as in the TUI).
    buttons: Vec<(u16, String)>,
}

/// A Markdown preview ready to paint.
pub(crate) struct LaidMarkdown {
    pub(crate) layout: std::rc::Rc<crate::markdown::MdLayout>,
    pub(crate) sx: Pixels,
    pub(crate) sy: Pixels,
    pub(crate) selection: Option<(usize, usize)>,
    pub(crate) colors: crate::markdown::PageColors,
}

/// What `prepaint` hands to `paint`.
pub struct Laid {
    frame: Frame,
    groups: Vec<LaidGroup>,
    dividers: Vec<Bounds<Pixels>>,
    divider_color: Hsla,
    shade_color: Hsla,
    cursor_color: Hsla,
    /// The theme's `editor` style: the background of a view that isn't text.
    editor: Style,
    cursor_style: CursorStyle,
    /// The caret is in the visible half of its blink (`cursor_blinking` off: always).
    show_cursor: bool,
    /// The window's cursor shape over the pointer's last surface (gui-k3); `None` while a prompt
    /// or overlay is up, whose native elements set their own cursors.
    cursor: Option<gpui::CursorStyle>,
    /// The editor popups, resolved to paint operations.
    popups: Vec<crate::popups::Op>,
    /// The find widget, built and laid out over the workspace.
    find: Option<gpui::AnyElement>,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Laid;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Laid {
        let system = window.text_system().clone();
        let ui_font = window.text_style().font();
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (cols, height) = metrics.cells(bounds);
        let origin = bounds.origin;
        self.root.update(cx, |root, _| {
            let mut layout = root.app.workspace_frame(
                cols.min(usize::from(u16::MAX)) as u16,
                height.min(usize::from(u16::MAX)) as u16,
            );
            let theme = &root.app.theme;
            let editor = theme.neutral("editor");
            let cursor_color = theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla);
            let divider = theme.neutral("editorGroup.border");
            let divider_color = divider.fg.or(divider.bg).map_or_else(Hsla::default, hsla);
            let shade = theme.neutral("editor.dropBackground");
            let shade_color = shade
                .bg
                .or(shade.fg)
                .map_or_else(Hsla::default, |c| hsla(c).opacity(0.4));
            let cursor_style = root.app.settings.cursor_style;
            let show_cursor = root.cursor_visible();
            let window_cursor = (!root.app.mouse_taken()).then(|| cursor_style_for(root.pointer));
            let shown: Vec<_> = layout
                .groups
                .iter()
                .filter(|g| g.content == GroupContent::Markdown)
                .map(|g| g.id)
                .collect();
            root.forget_markdown(&shown);
            let mut groups = Vec::new();
            let mut focused = None;
            for g in &mut layout.groups {
                // The text, diff, hex and shell tabs keep the last column for the scroll bar (a
                // text or diff tab a marks column left of it, and the last row for the sideways
                // bar too); the rows are laid out in what is left. A pass whose rows show the
                // sideways bar wanted / gone lays them out again with the other reserve, as the
                // TUI's second draw does — so the frame isn't one event late.
                let mut pass = 0;
                let (bars, views, diff, hex, shell, rows) = loop {
                    pass += 1;
                    let bars = match g.content {
                        GroupContent::Text | GroupContent::Diff | GroupContent::Hex | GroupContent::Shell => {
                            root.app.group_bar_geometry(g.id, g.editor)
                        }
                        _ => None,
                    };
                    let content = bars.as_ref().map_or(g.editor, |b| b.content);
                    let diff = if g.content == GroupContent::Diff {
                        root.app.group_diff(g.id, content.width, content.height)
                    } else {
                        None
                    };
                    let hex = if g.content == GroupContent::Hex {
                        root.app.group_hex(g.id, content.width, content.height)
                    } else {
                        None
                    };
                    let shell = if g.content == GroupContent::Shell {
                        root.app.group_shell(g.id, content.width, content.height)
                    } else {
                        None
                    };
                    let rows = if g.content == GroupContent::Text {
                        root.app
                            .group_layout(g.id, usize::from(content.width), usize::from(content.height))
                    } else {
                        None
                    };
                    // The bars and marks column, with the cells to paint (the text tab's gutter
                    // and text columns place its sideways bar).
                    let views = bars.as_ref().map(|b| {
                        root.app
                            .group_bar_views(g.id, b, rows.as_ref().map(|r| (r.gutter_cols, r.text_cols)))
                    });
                    if pass < 2 && views.as_ref().is_some_and(|v| v.relayout) {
                        continue;
                    }
                    break (bars, views, diff, hex, shell, rows);
                };
                g.diff = diff.as_ref().map(|d| d.hit.clone());
                g.hex = hex.as_ref().map(|r| (r.text, r.hit.clone()));
                g.shell = shell.clone();
                g.bars = views.clone();
                g.blame_hash = diff.as_ref().and_then(|d| d.hit.blame_hash.clone());
                if let Some(r) = &rows {
                    let content = bars.as_ref().map_or(g.editor, |b| b.content);
                    g.grid = EditorGrid {
                        gutter_cols: r.gutter_cols,
                        text_cols: r.text_cols,
                        // The rows drawn (`content`), not the editor's: a click on the sideways
                        // bar's row (or a drag's end there) must not land on a line below them.
                        rows: usize::from(content.height),
                    };
                    g.blame_hash = r.blame_hash.as_ref().map(|h| {
                        (
                            Rect::new((r.gutter_cols + h.col) as u16, h.row as u16, h.cells as u16, 1),
                            h.id.clone(),
                        )
                    });
                }
                let md = if g.content == GroupContent::Markdown {
                    let area = cell_bounds(origin, &metrics, g.editor);
                    root.typeset_markdown(g.id, area, &ui_font, &metrics, &system)
                } else {
                    None
                };
                let theme = &root.app.theme;
                let bar = resolve_tab_bar(&g.tab_bar.ops, theme);
                let splash = if g.content == GroupContent::Splash {
                    splash_items(g.editor.width, g.editor.height)
                        .into_iter()
                        .map(|i| (i.x, i.y, i.text, editor.patch(theme.neutral(i.key))))
                        .collect()
                } else {
                    Vec::new()
                };
                let banner = g.banner.as_ref().map(|b| {
                    let base = theme.neutral("banner");
                    LaidBanner {
                        row: b.hit.row,
                        base,
                        icon: base.patch(theme.neutral("banner.icon")),
                        button: base.patch(theme.neutral("banner.action")),
                        message: clip_cells(&b.message, b.room),
                        buttons: b
                            .hit
                            .actions
                            .iter()
                            .map(|(r, a)| (r.x, format!(" {} ", a.label())))
                            .collect(),
                    }
                });
                if g.active {
                    focused = Some((g.editor, g.grid, rows.as_ref().and_then(|r| r.cursor)));
                }
                groups.push(LaidGroup {
                    editor: cell_bounds(origin, &metrics, g.editor),
                    rows,
                    diff,
                    hex,
                    shell,
                    md,
                    bar,
                    splash,
                    shade: g.shade.map(|r| cell_bounds(origin, &metrics, r)),
                    banner,
                    bars: views,
                });
            }
            let dividers = layout
                .dividers
                .iter()
                .map(|d| cell_bounds(origin, &metrics, d.rect))
                .collect();
            root.app.fill_popups(&mut layout);
            let popups = crate::popups::popup_ops(&root.app.theme, &layout.popups, origin, &metrics);
            let (area, grid, cursor) = focused.unwrap_or((
                Rect::new(
                    0,
                    0,
                    cols.min(usize::from(u16::MAX)) as u16,
                    height.min(usize::from(u16::MAX)) as u16,
                ),
                EditorGrid {
                    gutter_cols: 0,
                    text_cols: cols,
                    rows: height,
                },
                None,
            ));
            let frame = Frame {
                bounds: cell_bounds(origin, &metrics, area),
                metrics: metrics.clone(),
                grid,
                cursor,
                origin,
                layout,
            };
            let has_keys = root.app.ui.focus == jed::gui::Focus::Find;
            let find = frame.layout.find.as_ref().map(|v| {
                gpui::IntoElement::into_any_element(crate::find::find_widget(
                    &root.app.theme,
                    v,
                    has_keys,
                    &frame.metrics,
                    &root.fields,
                ))
            });
            Laid {
                find,
                frame,
                groups,
                dividers,
                divider_color,
                shade_color,
                cursor_color,
                editor,
                cursor_style,
                show_cursor,
                cursor: window_cursor,
                popups,
            }
        })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        laid: &mut Laid,
        window: &mut Window,
        cx: &mut App,
    ) {
        // The pointer's shape over the whole window (the side, panel, status and terminal
        // elements only report where the pointer is; this element paints every frame).
        if let Some(cursor) = laid.cursor {
            window.set_window_cursor_style(cursor);
        }
        let focus = self.root.read(cx).focus.clone();
        window.handle_input(
            &focus,
            gpui::ElementInputHandler::new(laid.frame.bounds, self.root.clone()),
            cx,
        );
        let frame = laid.frame.clone();
        self.root.update(cx, |root, _| root.frame = Some(frame.clone()));
        self.listen(&frame, bounds, window);

        let m = &laid.frame.metrics;
        let editor_bg = laid.editor.bg.map_or_else(Hsla::default, hsla);
        for g in &laid.groups {
            match (&g.md, &g.rows, &g.diff, &g.hex, &g.shell) {
                (Some(md), ..) => md
                    .layout
                    .paint(g.editor, md.sx, md.sy, md.selection, md.colors, window, cx),
                (None, Some(rows), ..) => paint_rows(rows, g.editor, m, laid, window, cx),
                (None, None, Some(diff), _, _) => {
                    paint_cells(&diff.base, &diff.rows, diff.cursor, g.editor, m, laid, window, cx)
                }
                (None, None, None, Some(hex), _) => {
                    paint_cells(&hex.base, &hex.rows, hex.cursor, g.editor, m, laid, window, cx)
                }
                (None, None, None, None, Some(term)) => {
                    paint_cells(&term.base, &term.rows, term.cursor, g.editor, m, laid, window, cx)
                }
                // No text: the splash for an empty group.
                (None, None, None, None, None) => {
                    window.paint_quad(fill(g.editor, editor_bg));
                    for (x, y, text, style) in &g.splash {
                        let at = (g.editor.origin.x, g.editor.origin.y + m.line_height * f32::from(*y));
                        paint_text(text, usize::from(*x), style, &laid.editor, at, m, window, cx);
                    }
                }
            }
            if let Some(b) = &g.banner {
                let at = (
                    laid.frame.origin.x,
                    laid.frame.origin.y + m.line_height * f32::from(b.row.y),
                );
                window.paint_quad(fill(
                    cell_bounds(laid.frame.origin, m, b.row),
                    colors(&b.base, &b.base).1.unwrap_or_default(),
                ));
                let none = Style::new();
                paint_text("⚠", usize::from(b.row.x) + 1, &b.icon, &none, at, m, window, cx);
                paint_text(
                    &b.message,
                    usize::from(b.row.x) + 3,
                    &b.base,
                    &b.base,
                    at,
                    m,
                    window,
                    cx,
                );
                for (x, label) in &b.buttons {
                    paint_text(label, usize::from(*x), &b.button, &b.base, at, m, window, cx);
                }
            }
            // The scroll bars and marks column, over the cells the rows left for them.
            if let Some(bars) = &g.bars {
                if let Some(bar) = &bars.vertical {
                    let area = cell_bounds(laid.frame.origin, m, bar.area);
                    paint_cells(&bar.base, &bar.rows, None, area, m, laid, window, cx);
                }
                if let Some(marks) = &bars.marks {
                    let area = cell_bounds(laid.frame.origin, m, marks.area);
                    paint_cells(&marks.base, &marks.rows, None, area, m, laid, window, cx);
                }
                if let Some(bar) = &bars.horizontal {
                    let area = cell_bounds(laid.frame.origin, m, bar.area);
                    paint_cells(&bar.base, &bar.rows, None, area, m, laid, window, cx);
                }
            }
            paint_tab_bar(&g.bar, laid.frame.origin, m, window, cx);
        }
        for d in &laid.dividers {
            window.paint_quad(fill(*d, laid.divider_color));
        }
        for g in &laid.groups {
            if let Some(shade) = g.shade {
                window.paint_quad(fill(shade, laid.shade_color));
            }
        }
        if let Some(find) = laid.find.take() {
            use gpui::{ParentElement as _, Styled as _};
            let mut whole = gpui::IntoElement::into_any_element(
                gpui::div()
                    .relative()
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .child(find),
            );
            let space = bounds.size.map(gpui::AvailableSpace::Definite);
            whole.prepaint_as_root(bounds.origin, space, window, cx);
            whole.paint(window, cx);
        }
        // Over the find widget, as the TUI draws them and as `workspace_target` hit-tests them.
        crate::popups::paint(&laid.popups, laid.frame.origin, m, window, cx);
        self.root.update(cx, |root, _| root.app.after_frame());
    }
}

/// `text` cut to at most `max` cells.
fn clip_cells(text: &str, max: usize) -> String {
    let mut out = String::new();
    for g in text.graphemes(true) {
        if out.width() + g.width() > max {
            break;
        }
        out.push_str(g);
    }
    out
}

/// The neutral pointer shape (OSC 22's vocabulary, `App::pointer_for`) as gpui's cursor.
pub(crate) fn cursor_style_for(pointer: jed::gui::Pointer) -> gpui::CursorStyle {
    use gpui::CursorStyle;
    use jed::gui::Pointer;
    match pointer {
        Pointer::Default => CursorStyle::Arrow,
        Pointer::Text => CursorStyle::IBeam,
        Pointer::ColResize => CursorStyle::ResizeLeftRight,
        Pointer::RowResize => CursorStyle::ResizeUpDown,
        Pointer::Named("pointer") => CursorStyle::PointingHand,
        Pointer::Named("grab") => CursorStyle::OpenHand,
        Pointer::Named("grabbing") => CursorStyle::ClosedHand,
        Pointer::Named("crosshair") => CursorStyle::Crosshair,
        Pointer::Named("text") => CursorStyle::IBeam,
        Pointer::Named("vertical-text") => CursorStyle::IBeamCursorForVerticalLayout,
        Pointer::Named("ew-resize") => CursorStyle::ResizeLeftRight,
        Pointer::Named("ns-resize") => CursorStyle::ResizeUpDown,
        Pointer::Named(_) => CursorStyle::Arrow,
    }
}

/// A theme colour as gpui's.
pub(crate) fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2)).into()
}

/// A style's colours with `base` for what it leaves open: (foreground, background if any).
/// Reversed swaps them, the editor's own colours standing in for an open side (a theme with
/// neither gives transparent black: colours come from the theme only).
fn colors(style: &Style, base: &Style) -> (Hsla, Option<Hsla>) {
    let fg = style.fg.or(base.fg).map_or_else(Hsla::default, hsla);
    if style.mods.contains(Mods::REVERSED) {
        let swapped_fg = style.bg.or(base.bg).map_or_else(Hsla::default, hsla);
        return (swapped_fg, Some(fg));
    }
    (fg, style.bg.map(hsla))
}

/// `text` split into the pieces shaped on their own: each grapheme that isn't one single-width
/// char (a wide char, a cluster) alone, the rest in stretches. Each is (the cell it starts at,
/// its text, its cells wide, forced to that width as one cell).
fn pieces(text: &str) -> Vec<(usize, &str, usize, bool)> {
    let mut out = Vec::new();
    let mut cell = 0;
    // Where the stretch of plain chars being collected starts: (byte, cell).
    let mut stretch: Option<(usize, usize)> = None;
    for (at, g) in text.grapheme_indices(true) {
        if g.width() == 1 && g.chars().count() == 1 {
            stretch.get_or_insert((at, cell));
            cell += 1;
            continue;
        }
        if let Some((byte, start)) = stretch.take() {
            out.push((start, &text[byte..at], cell - start, true));
        }
        let w = g.width().max(1);
        out.push((cell, g, w, false));
        cell += w;
    }
    if let Some((byte, start)) = stretch {
        out.push((start, &text[byte..], cell - start, true));
    }
    out
}

/// Paints `text` starting at cell `col` of the row at `y`: its background (when it has one), then
/// the glyphs. `text_x` is the x of cell 0.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_text(
    text: &str,
    col: usize,
    style: &Style,
    base: &Style,
    (text_x, y): (Pixels, Pixels),
    m: &Metrics,
    window: &mut Window,
    cx: &mut App,
) {
    let (fg, bg) = colors(style, base);
    let cells = text.width();
    let x = text_x + m.advance * col as f32;
    if let Some(bg) = bg
        && (style.mods.contains(Mods::REVERSED) || style.bg != base.bg)
    {
        let bounds = gpui::Bounds::new(point(x, y), size(m.advance * cells as f32, m.line_height));
        window.paint_quad(fill(bounds, bg));
    }
    let underline = (style.mods.contains(Mods::UNDERLINED) || style.underline.is_some()).then(|| UnderlineStyle {
        thickness: px(1.),
        color: Some(style.underline.map_or(fg, hsla)),
        // A coloured underline is a squiggle (diagnostics, spelling).
        wavy: style.underline.is_some(),
    });
    let strikethrough = style.mods.contains(Mods::CROSSED_OUT).then(|| StrikethroughStyle {
        thickness: px(1.),
        color: Some(fg),
    });
    let mut font = m.font.clone();
    if style.mods.contains(Mods::BOLD) {
        font = font.bold();
    }
    if style.mods.contains(Mods::ITALIC) {
        font = font.italic();
    }
    for (cell, piece, width, one_cell) in pieces(text) {
        if underline.is_none() && piece.trim().is_empty() {
            continue;
        }
        let run = TextRun {
            len: piece.len(),
            font: font.clone(),
            color: fg,
            background_color: None,
            underline,
            strikethrough,
        };
        // One cell of advance per char, or the piece's own width for a single wide grapheme.
        let force = if one_cell { m.advance } else { m.advance * width as f32 };
        let line =
            window
                .text_system()
                .shape_line(SharedString::from(piece.to_string()), m.font_size, &[run], Some(force));
        let at = point(x + m.advance * cell as f32, y);
        // A paint failure is a missing glyph at worst; the frame goes on.
        let _ = line.paint(at, m.line_height, TextAlign::Left, None, window, cx);
    }
}

/// The grapheme of `run` drawn at text column `col`, if it covers it.
fn char_at(run: &Run, col: usize) -> Option<&str> {
    let mut at = run.col;
    for g in run.text.graphemes(true) {
        let w = g.width().max(1);
        if (at..at + w).contains(&col) {
            return Some(g);
        }
        at += w;
    }
    None
}

/// Paints the whole layout: backgrounds, gutter, rulers, runs, then the primary cursor.
fn paint_rows(rows: &EditorRows, area: Bounds<Pixels>, m: &Metrics, laid: &Laid, window: &mut Window, cx: &mut App) {
    let origin = area.origin;
    let width = area.size.width;
    let text_x = origin.x + m.advance * rows.gutter_cols as f32;
    window.paint_quad(fill(area, rows.base.bg.map_or_else(Hsla::default, hsla)));
    let ruler_color = rows.ruler_style.fg.or(rows.ruler_style.bg).map(hsla);
    for (i, row) in rows.rows.iter().enumerate() {
        let y = origin.y + m.line_height * i as f32;
        if row.style.bg.is_some() && row.style.bg != rows.base.bg {
            let bounds = gpui::Bounds::new(point(origin.x, y), size(width, m.line_height));
            window.paint_quad(fill(bounds, row.style.bg.map_or_else(Hsla::default, hsla)));
        }
        if let Some((text, style)) = &row.number {
            paint_text(
                text,
                0,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        if let Some((glyph, style)) = &row.marker {
            let col = rows.gutter_cols.saturating_sub(1);
            paint_text(
                glyph,
                col,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        // Rulers show only where no text is.
        if let Some(color) = ruler_color {
            for &col in &rows.rulers {
                let covered = row.runs.iter().any(|r| r.col <= col && col < r.col + r.text.width());
                if !covered {
                    let bounds =
                        gpui::Bounds::new(point(text_x + m.advance * col as f32, y), size(px(1.), m.line_height));
                    window.paint_quad(fill(bounds, color));
                }
            }
        }
        for run in &row.runs {
            paint_text(&run.text, run.col, &run.style, &rows.base, (text_x, y), m, window, cx);
        }
    }
    if laid.show_cursor
        && let Some((col, row)) = rows.cursor
    {
        let at = point(text_x + m.advance * col as f32, origin.y + m.line_height * row as f32);
        match laid.cursor_style {
            CursorStyle::Line => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(px(2.), m.line_height)),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Underline => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at + point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Block => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(m.advance, m.line_height)),
                    laid.cursor_color,
                ));
                // The character under it, in the editor's background.
                let under = rows
                    .rows
                    .get(row)
                    .and_then(|r| r.runs.iter().find_map(|run| char_at(run, col)));
                if let Some(g) = under {
                    let inverse = Style {
                        fg: rows.base.bg,
                        ..Style::new()
                    };
                    paint_text(
                        g,
                        col,
                        &inverse,
                        &rows.base,
                        (text_x, origin.y + m.line_height * row as f32),
                        m,
                        window,
                        cx,
                    );
                }
            }
        }
    }
}

/// Paints a diff or hex tab's neutral rows: the base fill, then each row's runs (a diff's header,
/// line numbers, highlights and buttons, a hex tab's offsets, bytes and inspector are all runs of
/// the model), then the caret.
#[allow(clippy::too_many_arguments)]
fn paint_cells(
    base: &Style,
    rows: &[Vec<Run>],
    cursor: Option<(u16, u16)>,
    area: Bounds<Pixels>,
    m: &Metrics,
    laid: &Laid,
    window: &mut Window,
    cx: &mut App,
) {
    paint_cells_with(
        base,
        rows,
        cursor.filter(|_| laid.show_cursor),
        area,
        m,
        laid.cursor_style,
        laid.cursor_color,
        window,
        cx,
    );
}

/// `paint_cells`, with the caret's style and colour given (a panel's task terminal and the editor's
/// diff / hex / shell tabs share it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_cells_with(
    base: &Style,
    rows: &[Vec<Run>],
    cursor: Option<(u16, u16)>,
    area: Bounds<Pixels>,
    m: &Metrics,
    cursor_style: CursorStyle,
    cursor_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = area.origin;
    window.paint_quad(fill(area, base.bg.map_or_else(Hsla::default, hsla)));
    for (i, row) in rows.iter().enumerate() {
        let y = origin.y + m.line_height * i as f32;
        for run in row {
            paint_text(&run.text, run.col, &run.style, base, (origin.x, y), m, window, cx);
        }
    }
    if let Some((col, row)) = cursor {
        let at = point(
            origin.x + m.advance * f32::from(col),
            origin.y + m.line_height * f32::from(row),
        );
        let (offset, extent) = match cursor_style {
            CursorStyle::Underline => (point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
            _ => (point(px(0.), px(0.)), size(px(2.), m.line_height)),
        };
        window.paint_quad(fill(gpui::Bounds::new(at + offset, extent), cursor_color));
    }
}

/// A tab bar's ops with their styles resolved (shared with the terminal area's element).
pub(crate) fn resolve_tab_bar(ops: &[TabOp], theme: &jed::gui::Theme) -> Vec<(TabOp, Style)> {
    ops.iter()
        .map(|op| {
            let keys = match op {
                TabOp::Fill { style, .. } | TabOp::Text { style, .. } => style,
            };
            (op.clone(), keys.neutral(theme))
        })
        .collect()
}

/// Paints a tab bar's resolved ops at `origin` (shared with the terminal area's element).
pub(crate) fn paint_tab_bar(
    bar: &[(TabOp, Style)],
    origin: Point<Pixels>,
    m: &Metrics,
    window: &mut Window,
    cx: &mut App,
) {
    for (op, style) in bar {
        match op {
            TabOp::Fill { rect, .. } => {
                if let Some(bg) = style.bg {
                    window.paint_quad(fill(cell_bounds(origin, m, *rect), hsla(bg)));
                }
            }
            TabOp::Text { x, y, text, max, .. } => {
                let text = clip_cells(text, usize::from(*max));
                let at = (origin.x, origin.y + m.line_height * f32::from(*y));
                paint_text(&text, usize::from(*x), style, &Style::new(), at, m, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_one_piece_and_wide_chars_stand_alone() {
        assert_eq!(pieces("hello"), vec![(0, "hello", 5, true)]);
        assert_eq!(
            pieces("a世b"),
            vec![(0, "a", 1, true), (1, "世", 2, false), (3, "b", 1, true)]
        );
        assert_eq!(pieces(""), vec![]);
        // A combining mark makes a cluster of its own, one cell wide.
        assert_eq!(pieces("e\u{301}x"), vec![(0, "e\u{301}", 1, false), (1, "x", 1, true)]);
    }

    #[test]
    fn cursor_shapes_map_the_neutral_vocabulary() {
        use gpui::CursorStyle;
        use jed::gui::Pointer;
        for (pointer, want) in [
            (Pointer::Default, CursorStyle::Arrow),
            (Pointer::Text, CursorStyle::IBeam),
            (Pointer::ColResize, CursorStyle::ResizeLeftRight),
            (Pointer::RowResize, CursorStyle::ResizeUpDown),
            (Pointer::Named("pointer"), CursorStyle::PointingHand),
            (Pointer::Named("grab"), CursorStyle::OpenHand),
            (Pointer::Named("grabbing"), CursorStyle::ClosedHand),
            (Pointer::Named("crosshair"), CursorStyle::Crosshair),
            (
                Pointer::Named("vertical-text"),
                CursorStyle::IBeamCursorForVerticalLayout,
            ),
            (Pointer::Named("wait"), CursorStyle::Arrow),
        ] {
            assert_eq!(cursor_style_for(pointer), want, "{pointer:?}");
        }
    }

    #[test]
    fn colours_reverse_with_the_editor_colours_for_open_sides() {
        let base = Style::new().fg(Rgb(1, 1, 1)).bg(Rgb(2, 2, 2));
        let (fg, bg) = colors(&Style::new().fg(Rgb(9, 9, 9)), &base);
        assert_eq!((fg, bg), (hsla(Rgb(9, 9, 9)), None));
        let reversed = Style::new().add_modifier(Mods::REVERSED);
        let (fg, bg) = colors(&reversed, &base);
        assert_eq!((fg, bg), (hsla(Rgb(2, 2, 2)), Some(hsla(Rgb(1, 1, 1)))));
    }
}
