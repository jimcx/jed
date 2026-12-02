//! The tab bar as a neutral model: `model` gives a group's `TabBarModel` (the tabs' ids, kinds,
//! labels, descriptions, dirty / deleted marks and the bar's state) for a frontend that lays it
//! out itself; `tab_bar` lays a group's tabs out in a bar of cells and returns the paint
//! operations (fills and clipped texts, each naming theme keys) and the hit data, building its
//! labels from the same items. `ui/tabs.rs` paints the TUI's cells. See it for what the bar shows
//! (dirty marks, deleted names, overflow arrows, the group number, the drop marker, the touch
//! layout).

use jtui::tabs::TabMetrics;
use ratatui::layout::Rect;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::buffer::Buffers;
use crate::group::{Group, Tab};
use crate::layout::{TabArrows, TabHit};

/// What the tab bar drew: each tab shown, and the scroll arrows when the tabs overflow.
#[derive(Debug, Default, Clone)]
pub struct TabBarHit {
    pub tabs: Vec<TabHit>,
    pub arrows: Option<TabArrows>,
    /// The `+` target's x range (touch layout).
    pub new_tab: Option<std::ops::Range<u16>>,
}

/// A style as theme keys: `base`, with `over` (a modifier key) patched on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub base: &'static str,
    pub over: Option<&'static str>,
}

impl Keys {
    const fn of(base: &'static str) -> Keys {
        Keys { base, over: None }
    }

    const fn over(base: &'static str, over: &'static str) -> Keys {
        Keys { base, over: Some(over) }
    }

    /// The neutral style these keys give in `theme`.
    pub fn neutral(&self, theme: &crate::theme::Theme) -> jtui::style::Style {
        let base = theme.neutral(self.base);
        match self.over {
            Some(over) => base.patch(theme.neutral(over)),
            None => base,
        }
    }

    /// The ratatui style these keys give in `theme`.
    pub fn ratatui(&self, theme: &crate::theme::Theme) -> ratatui::style::Style {
        let base = theme.get(self.base);
        match self.over {
            Some(over) => base.patch(theme.get(over)),
            None => base,
        }
    }
}

/// One paint operation, in the order they are applied (later ones patch what earlier ones drew).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Sets the style of every cell of `rect`.
    Fill { rect: Rect, style: Keys },
    /// `text` from cell (`x`, `y`), at most `max` cells wide.
    Text {
        x: u16,
        y: u16,
        text: String,
        max: u16,
        style: Keys,
    },
}

/// A group's tab bar: what to paint and what it drew for hit-testing.
#[derive(Debug, Default, Clone)]
pub struct TabBar {
    pub ops: Vec<Op>,
    pub hit: TabBarHit,
}

pub use crate::group::max_offset;

/// `text` starting at column `x` (left of `lo` when the tab is cut there) on row `y`, only the
/// characters wholly within `lo..hi`.
fn put_clipped(ops: &mut Vec<Op>, x: i32, y: u16, text: &str, lo: u16, hi: u16, style: Keys) {
    let mut at = x;
    for (b, ch) in text.char_indices() {
        let w = ch.width().unwrap_or(0) as i32;
        if w > 0 && at >= i32::from(lo) {
            if at < i32::from(hi) {
                ops.push(Op::Text {
                    x: at as u16,
                    y,
                    text: text[b..].to_string(),
                    max: (i32::from(hi) - at) as u16,
                    style,
                });
            }
            return;
        }
        at += w;
    }
}

/// A tab's width in a bar for `metrics`.
pub fn tab_width(name: &str, metrics: &TabMetrics) -> u16 {
    metrics.tab_width(name.width() as u16)
}

/// What a tab shows, for a frontend drawing its own icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Text,
    Diff,
    Hex,
    Markdown,
    Shell,
}

/// One tab in a bar model: what a native frontend draws for it.
#[derive(Debug, Clone, PartialEq)]
pub struct TabItem {
    pub index: usize,
    pub kind: TabKind,
    /// The tab's label: its file's name, a diff's title, `Preview name`, a shell's command.
    pub title: String,
    /// The parent folder, set only when another tab of the group has the same title (VS Code);
    /// the terminal frontend ignores it.
    pub description: Option<String>,
    /// The file was deleted on disk (the terminal frontend appends ` (deleted)`).
    pub deleted: bool,
    pub dirty: bool,
    /// A shell tab's state glyph's theme key.
    pub mark: Option<&'static str>,
    pub active: bool,
}

/// A group's tab bar as a model: the tabs in order and the bar's state. A frontend lays this
/// out itself (the TUI in cells, jed-gui in pixels); it carries no cells.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabBarModel {
    pub tabs: Vec<TabItem>,
    pub active: usize,
    /// The focused group's active tab is bright; other groups' active tabs are dimmer.
    pub active_group: bool,
    /// The group's 1-based place in reading order (a terminal area's group: `TERMINAL_KEYS`), or
    /// `None` with a single group.
    pub number: Option<String>,
    /// The gap a dragged tab would land in.
    pub drop: Option<usize>,
    /// The tab a finger has picked up (touch layout).
    pub lifted: Option<usize>,
}

/// One tab's data before it becomes a [`TabItem`] or the TUI's `Label`.
struct Item<'a> {
    kind: TabKind,
    title: String,
    path: Option<&'a std::path::Path>,
    deleted: bool,
    dirty: bool,
    mark: Option<&'static str>,
}

/// Every tab of `group`, in order.
fn items<'a>(group: &'a Group, buffers: &'a Buffers) -> Vec<Item<'a>> {
    group
        .tabs
        .iter()
        .map(|t| match t {
            Tab::Diff(d) => Item {
                kind: TabKind::Diff,
                title: d.title(),
                path: Some(d.path.as_path()),
                deleted: false,
                dirty: false,
                mark: None,
            },
            Tab::Hex(h) => Item {
                kind: TabKind::Hex,
                title: h.name(),
                path: Some(h.path.as_path()),
                deleted: h.deleted,
                dirty: false,
                mark: None,
            },
            Tab::Markdown(m) => Item {
                kind: TabKind::Markdown,
                title: m.title(),
                path: m.path.as_deref(),
                deleted: false,
                dirty: false,
                mark: None,
            },
            Tab::Shell(s) => Item {
                kind: TabKind::Shell,
                title: s.title.clone(),
                path: None,
                deleted: false,
                dirty: false,
                mark: Some(if !s.idle {
                    "tab.shellRunning"
                } else if s.error {
                    "tab.shellError"
                } else {
                    "tab.shellIdle"
                }),
            },
            Tab::Text(t) => {
                let buf = buffers.get(t.buffer);
                Item {
                    kind: TabKind::Text,
                    title: buf.map(|b| b.name()).unwrap_or_default(),
                    path: buf.map(|b| b.path.as_path()),
                    deleted: buf.is_some_and(|b| b.deleted),
                    dirty: buf.is_some_and(|b| b.is_dirty()),
                    mark: None,
                }
            }
        })
        .collect()
}

/// The parent folder shown for a tab whose title another tab shares (VS Code's description).
fn description(path: &std::path::Path) -> Option<String> {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
}

/// A group's tab bar model. `active_group`: this is the focused group; `drop`: the gap a
/// dragged tab would land in; `number`: the group's label (see [`TabBarModel::number`]);
/// `lifted`: the tab a finger has picked up.
pub fn model(
    group: &Group,
    buffers: &Buffers,
    active_group: bool,
    drop: Option<usize>,
    number: Option<String>,
    lifted: Option<usize>,
) -> TabBarModel {
    let items = items(group, buffers);
    // Titles that more than one tab shares: their tabs show the parent folder (VS Code).
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for item in &items {
        *counts.entry(item.title.clone()).or_default() += 1;
    }
    let active = group.active;
    TabBarModel {
        tabs: items
            .into_iter()
            .enumerate()
            .map(|(index, item)| TabItem {
                description: item
                    .path
                    .filter(|_| counts.get(&item.title).copied().unwrap_or(0) > 1)
                    .and_then(description),
                index,
                kind: item.kind,
                title: item.title,
                deleted: item.deleted,
                dirty: item.dirty,
                mark: item.mark,
                active: index == active,
            })
            .collect(),
        active,
        active_group,
        number,
        drop,
        lifted,
    }
}

/// One tab's label: its text, and how it is marked.
struct Label {
    name: String,
    dirty: bool,
    deleted: bool,
    /// A shell tab's state glyph (the name's last character) and the theme key for its colour.
    mark: Option<&'static str>,
}

/// Label of every tab of `group`.
fn labels(group: &Group, buffers: &Buffers) -> Vec<Label> {
    items(group, buffers)
        .into_iter()
        .map(|item| {
            let mut name = item.title;
            if item.deleted {
                name.push_str(" (deleted)");
            }
            Label {
                name,
                dirty: item.dirty,
                deleted: item.deleted,
                mark: item.mark,
            }
        })
        .collect()
}

/// Every tab's width in a bar for `metrics` (what `tab_bar` lays out and the touch swipe scrolls by).
pub fn widths(group: &Group, buffers: &Buffers, metrics: &TabMetrics) -> Vec<u32> {
    labels(group, buffers)
        .iter()
        .map(|l| u32::from(tab_width(&l.name, metrics)))
        .collect()
}

/// The keys that focus the terminal area's first three groups (`Command::FocusTerminal`), shown in their bars.
pub const TERMINAL_KEYS: [char; 3] = ['t', 'y', 'u'];

/// Lays out `group`'s tab bar in `area` (already clipped to the screen).
/// `active_group`: the focused group's active tab is bright; other groups' active tabs are dimmer.
/// `drop`: the gap a dragged tab would land in, drawn as one marker cell.
/// `number`: the group's 1-based place in reading order (a terminal area's group: the letter of its
/// Cmd key, `TERMINAL_KEYS`), or `None` with a single group.
/// `lifted`: the tab a finger has picked up (touch layout).
#[allow(clippy::too_many_arguments)]
pub fn tab_bar(
    area: Rect,
    group: &mut Group,
    buffers: &Buffers,
    active_group: bool,
    drop: Option<usize>,
    number: Option<String>,
    metrics: &TabMetrics,
    lifted: Option<usize>,
) -> TabBar {
    let mut ops = vec![Op::Fill {
        rect: area,
        style: Keys::of("tabBar"),
    }];
    if area.width == 0 || area.height == 0 {
        return TabBar {
            ops,
            hit: TabBarHit::default(),
        };
    }
    let done = |ops: Vec<Op>, hit: TabBarHit| TabBar { ops, hit };

    // The number takes the bar's last cells; the tabs, arrows and drop marker stay in `bar`,
    // left of it. Clicking those cells is a click on the bar (`Hit::TabBar`), which focuses it.
    let label = number;
    let label_w = label.as_ref().map_or(0, |l| l.width() as u16).min(area.width);
    let bar = Rect {
        width: area.width - label_w,
        ..area
    };
    let text_y = area.y + metrics.text_row(area.height);
    if let Some(label) = &label {
        ops.push(Op::Text {
            x: area.x + bar.width,
            y: text_y,
            text: label.clone(),
            max: label_w,
            style: Keys::of("tab.groupNumber"),
        });
    }
    if bar.width == 0 {
        return done(ops, TabBarHit::default());
    }
    // The touch layout's `+` takes the bar's right end; the tabs and arrows share what's left.
    let mut bar = bar;
    let mut new_tab = None;
    if metrics.new_tab > 0 && bar.width > metrics.new_tab {
        bar.width -= metrics.new_tab;
        let x = bar.x + bar.width;
        let style = Keys::of("tab.scrollArrow");
        ops.push(Op::Fill {
            rect: Rect::new(x, bar.y, metrics.new_tab, bar.height),
            style,
        });
        ops.push(Op::Text {
            x: x + metrics.new_tab / 2,
            y: text_y,
            text: "+".into(),
            max: u16::MAX,
            style,
        });
        new_tab = Some(x..x + metrics.new_tab);
    }

    // Label and width for every tab: " name ● " / " name × ".
    let labels = labels(group, buffers);
    if labels.is_empty() {
        return done(
            ops,
            TabBarHit {
                new_tab,
                ..TabBarHit::default()
            },
        );
    }
    let width = |name: &str| tab_width(name, metrics);
    let widths: Vec<u32> = labels.iter().map(|l| width(&l.name) as u32).collect();

    // Tabs wider than the bar: `‹` / `›` at its ends scroll it, the tabs between them.
    let overflow = crate::group::tabs_overflow(&widths, bar.width, *metrics);
    let (left, right) = if overflow {
        (bar.x + metrics.arrow, bar.x + bar.width - metrics.arrow)
    } else {
        (bar.x, bar.x + bar.width)
    };
    let max_scroll = group.fit_tabs(&widths, bar.width, *metrics);

    let mut arrows = None;
    if overflow {
        let arrow = |enabled: bool| {
            Keys::of(if enabled {
                "tab.scrollArrow"
            } else {
                "tab.scrollArrow.disabled"
            })
        };
        let (back_style, forward_style) = (
            arrow(group.scroll > 0 || group.shift > 0),
            arrow(group.scroll < max_scroll),
        );
        let (back, forward) = (bar.x..left, right..bar.x + bar.width);
        if metrics.arrow > 1 {
            ops.push(Op::Fill {
                rect: Rect::new(back.start, bar.y, metrics.arrow, bar.height),
                style: back_style,
            });
            ops.push(Op::Fill {
                rect: Rect::new(forward.start, bar.y, metrics.arrow, bar.height),
                style: forward_style,
            });
        }
        ops.push(Op::Text {
            x: back.start + metrics.arrow_reach(),
            y: text_y,
            text: "‹".into(),
            max: u16::MAX,
            style: back_style,
        });
        ops.push(Op::Text {
            x: forward.start + metrics.arrow_reach(),
            y: text_y,
            text: "›".into(),
            max: u16::MAX,
            style: forward_style,
        });
        arrows = Some(TabArrows { back, forward });
    }

    let mut hits = Vec::new();
    // Where the next tab starts: left of `left` for a first tab cut by a swipe.
    let mut vx = i32::from(left) - i32::from(group.shift);
    for (i, label) in labels.iter().enumerate().skip(group.scroll) {
        if vx >= i32::from(right) {
            break;
        }
        let Label {
            name,
            dirty,
            deleted,
            mark,
        } = label;
        // Cut at the right edge as before (its `×` moves in); at the left only drawn from `left`.
        let w = i32::from(width(name)).min(i32::from(right) - vx);
        let (x0, x1) = (vx.max(i32::from(left)) as u16, (vx + w) as u16);
        let key = match (i == group.active, active_group) {
            _ if lifted == Some(i) => "tab.lifted",
            (true, true) => "tab.active",
            (true, false) => "tab.unfocusedActive",
            _ => "tab.inactive",
        };
        let style = Keys::of(key);
        ops.push(Op::Fill {
            rect: Rect {
                x: x0,
                y: area.y,
                width: x1 - x0,
                height: area.height,
            },
            style,
        });
        let name_style = if *deleted {
            Keys::over(key, "tab.deleted")
        } else {
            style
        };
        let pad = i32::from(metrics.pad);
        put_clipped(&mut ops, vx + pad, text_y, name, x0, x1, name_style);
        if let Some(over) = mark
            && let Some(glyph) = name.chars().last()
        {
            // The state glyph is the label's last cell, in its own colour (the tab's otherwise).
            let glyph_x = vx + pad - 1 + name.width() as i32;
            if glyph_x >= i32::from(x0) && glyph_x < i32::from(x1) {
                ops.push(Op::Text {
                    x: glyph_x as u16,
                    y: text_y,
                    text: glyph.to_string(),
                    max: 1,
                    style: Keys::over(key, over),
                });
            }
        }
        let close_x = vx + (w - pad - 1).max(0);
        if close_x > vx + pad && close_x >= i32::from(x0) && close_x < i32::from(right) {
            ops.push(Op::Text {
                x: close_x as u16,
                y: text_y,
                text: if *dirty { "●" } else { "×" }.into(),
                max: 1,
                style,
            });
        }
        // A `×` cut off at the left has no target; the press there is on the tab.
        let (close_x0, close_x1) = if close_x >= i32::from(x0) {
            let reach = i32::from(metrics.close_reach());
            (
                (close_x - reach).max(i32::from(x0)) as u16,
                (close_x + reach + 1).min(i32::from(x1)).max(close_x + 1) as u16,
            )
        } else {
            (x0, x0)
        };
        hits.push(TabHit {
            index: i,
            x0,
            x1,
            close_x0,
            close_x1,
        });
        vx += w;
    }
    if let Some(index) = drop {
        // The gap before tab `index`, or after the last tab drawn at the bar's end; kept inside
        // the drawn area (between the arrows, while they are there). On a scrolled bar a gap
        // can name a tab that isn't drawn: it is the one just after the last drawn tab.
        let x = match hits.iter().find(|t| t.index == index).map(|t| t.x0) {
            Some(x) => x,
            None => match hits.last() {
                Some(t) if index > t.index => t.x1,
                _ => left,
            },
        };
        let x = x.clamp(left, right.saturating_sub(1));
        ops.push(Op::Fill {
            rect: Rect {
                x,
                y: area.y,
                width: 1,
                height: area.height,
            },
            style: Keys::of("tab.dropMarker"),
        });
    }
    done(
        ops,
        TabBarHit {
            tabs: hits,
            arrows,
            new_tab,
        },
    )
}
