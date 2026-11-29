//! What the shared widgets need of a colour theme (`Styles`: a ratatui style by key), and the
//! frontend-neutral style a `theme::Theme` stores: RGB colours and modifier bits, which the TUI
//! converts to ratatui (`Style::to_ratatui`, 24-bit or the nearest of 256 colours) and the GUI to
//! its own colours. Only the `theme.rs` files build these from colours.

/// A key to ratatui `Style` map (VS Code colour keys such as `scrollbarSlider.background`).
/// Missing keys give the default style.
pub trait Styles {
    fn get(&self, key: &str) -> ratatui::style::Style;
}

/// A 24-bit colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// From `0xRRGGBB`.
    pub const fn hex(hex: u32) -> Self {
        Self((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }
}

/// Text modifier bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const BOLD: Mods = Mods(1);
    pub const ITALIC: Mods = Mods(2);
    pub const UNDERLINED: Mods = Mods(4);
    pub const REVERSED: Mods = Mods(8);
    pub const CROSSED_OUT: Mods = Mods(16);
    pub const DIM: Mods = Mods(32);

    pub const fn contains(self, other: Mods) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn union(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
}

impl std::ops::BitOr for Mods {
    type Output = Mods;

    fn bitor(self, other: Mods) -> Mods {
        self.union(other)
    }
}

/// A frontend-neutral style: optional foreground, background and underline colours, and modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub underline: Option<Rgb>,
    pub mods: Mods,
}

impl Style {
    pub const fn new() -> Self {
        Self {
            fg: None,
            bg: None,
            underline: None,
            mods: Mods::NONE,
        }
    }

    pub const fn fg(mut self, c: Rgb) -> Self {
        self.fg = Some(c);
        self
    }

    pub const fn bg(mut self, c: Rgb) -> Self {
        self.bg = Some(c);
        self
    }

    pub const fn underline_color(mut self, c: Rgb) -> Self {
        self.underline = Some(c);
        self
    }

    pub const fn add_modifier(mut self, m: Mods) -> Self {
        self.mods = self.mods.union(m);
        self
    }

    /// `self` with `other`'s set fields on top (ratatui's `Style::patch`: a colour `other` has
    /// replaces ours, modifiers add up).
    pub const fn patch(self, other: Style) -> Self {
        Self {
            fg: if other.fg.is_some() { other.fg } else { self.fg },
            bg: if other.bg.is_some() { other.bg } else { self.bg },
            underline: if other.underline.is_some() {
                other.underline
            } else {
                self.underline
            },
            mods: self.mods.union(other.mods),
        }
    }

    /// As a ratatui style, its colours in 24 bits or the nearest of 256 colours.
    pub fn to_ratatui(self, truecolor: bool) -> ratatui::style::Style {
        crate::theme::to_ratatui(self, truecolor)
    }
}
