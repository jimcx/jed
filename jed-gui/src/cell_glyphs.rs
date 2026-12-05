//! Block elements (U+2580–259F) and straight box-drawing lines (U+2500–257F) drawn as rectangles
//! that fill the cell, in device pixels, instead of font glyphs. A font's `█` or `│` stops short
//! of the cell's line height and lands on fractional pixels, so blocks and boxes show seams between
//! rows and columns (the splash logo, tables, a shell tab's bars). Rounded corners and diagonals
//! (U+256D–2573) stay with the font. `rects` is pure geometry; `editor::paint_text` paints it.

/// A cell's bounds in device pixels (`x1`, `y1` exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

/// A rectangle to fill in device pixels, with the share of the text colour's alpha it takes
/// (below 1 only for the shades).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub alpha: f32,
}

/// Whether `c` is drawn here rather than by the font.
pub fn drawn(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{256C}' | '\u{2574}'..='\u{259F}')
}

/// A light line's thickness in device pixels for a font of `font_px` device pixels: heavy is
/// twice it, a double line two of it with one of it between.
pub fn thickness(font_px: f32) -> i32 {
    ((font_px / 14.).round() as i32).max(1)
}

/// The rectangles that draw `c` in `cell` with light lines `t` pixels thick; empty when `c` isn't
/// `drawn`.
pub fn rects(c: char, cell: Cell, t: i32) -> Vec<Rect> {
    if let Some(parts) = block(c) {
        let (w, h) = ((cell.x1 - cell.x0) as f32, (cell.y1 - cell.y0) as f32);
        let x = |f: f32| cell.x0 + (w * f).round() as i32;
        let y = |f: f32| cell.y0 + (h * f).round() as i32;
        return parts
            .iter()
            .map(|&(x0, y0, x1, y1, alpha)| Rect {
                x0: x(x0),
                y0: y(y0),
                x1: x(x1),
                y1: y(y1),
                alpha,
            })
            .collect();
    }
    let solid = |[x0, x1, y0, y1]: [i32; 4]| Rect {
        x0,
        y0,
        x1,
        y1,
        alpha: 1.,
    };
    if let Some((horizontal, weight, n)) = dashes(c) {
        let (along, across) = if horizontal {
            ((cell.x0, cell.x1), (cell.y0, cell.y1))
        } else {
            ((cell.y0, cell.y1), (cell.x0, cell.x1))
        };
        let (c0, c1) = band(across, width(weight, t));
        let len = along.1 - along.0;
        return (0..n)
            .map(|i| {
                let (s, e) = (along.0 + len * i / n, along.0 + len * (i + 1) / n);
                let gap = if e - s >= 2 {
                    (((e - s) as f32 * 0.4).round() as i32).max(1)
                } else {
                    0
                };
                let (s, e) = (s + gap / 2, e - (gap - gap / 2));
                solid(if horizontal { [s, e, c0, c1] } else { [c0, c1, s, e] })
            })
            .collect();
    }
    let Some([up, right, down, left]) = arms(c) else {
        return Vec::new();
    };
    let mut out: Vec<Rect> = axis(left, right, up, down, (cell.x0, cell.x1), (cell.y0, cell.y1), t)
        .into_iter()
        .map(solid)
        .collect();
    out.extend(
        axis(up, down, left, right, (cell.y0, cell.y1), (cell.x0, cell.x1), t)
            .into_iter()
            .map(|[a0, a1, c0, c1]| solid([c0, c1, a0, a1])),
    );
    out
}

/// A line's weight on one arm of a box-drawing character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum W {
    N,
    L,
    H,
    D,
}
use W::{D, H, L, N};

fn width(w: W, t: i32) -> i32 {
    match w {
        N => 0,
        L => t,
        H => 2 * t,
        D => 3 * t,
    }
}

/// `w` pixels centred in `lo..hi`.
fn band((lo, hi): (i32, i32), w: i32) -> (i32, i32) {
    let s = lo + (hi - lo - w) / 2;
    (s, s + w)
}

/// The arms along one axis, as `[along0, along1, across0, across1]`: `a` runs from the cell's
/// start (`along.0`) to its middle, `b` from the middle to its end; `pa` / `pb` are the arms across
/// it on the `across.0` / `across.1` side, which the lines meet. A double line's two strokes stop
/// at the near stroke across when an arm is on their side (an inner corner), else at the far one;
/// a single line stops at a double line it meets from one side only (`╟`), else at the far side.
fn axis(a: W, b: W, pa: W, pb: W, along: (i32, i32), across: (i32, i32), t: i32) -> Vec<[i32; 4]> {
    let pw = width(pa, t).max(width(pb, t)).max(t);
    let (pl, pr) = band(along, pw);
    let mut out = Vec::new();
    // `start` is whether the arm runs from the cell's start; `inner` picks the near stroke's end.
    let mut arm = |w: W, opposite: W, start: bool| {
        let span = |inner: bool| match (start, inner) {
            (true, false) => (along.0, pr),
            (true, true) => (along.0, pl + t),
            (false, false) => (pl, along.1),
            (false, true) => (pr - t, along.1),
        };
        match w {
            N => {}
            D => {
                let (c0, _) = band(across, 3 * t);
                let (s, e) = span(pa != N);
                out.push([s, e, c0, c0 + t]);
                let (s, e) = span(pb != N);
                out.push([s, e, c0 + 2 * t, c0 + 3 * t]);
            }
            _ => {
                let (c0, c1) = band(across, width(w, t));
                let (s, e) = span(pa == D && pb == D && opposite == N);
                out.push([s, e, c0, c1]);
            }
        }
    };
    arm(a, b, true);
    arm(b, a, false);
    out
}

/// A rectangle as fractions of the cell: (x0, y0, x1, y1, alpha).
type Part = (f32, f32, f32, f32, f32);

/// A block element's rectangles.
fn block(c: char) -> Option<&'static [Part]> {
    const UL: Part = (0., 0., 0.5, 0.5, 1.);
    const UR: Part = (0.5, 0., 1., 0.5, 1.);
    const LL: Part = (0., 0.5, 0.5, 1., 1.);
    const LR: Part = (0.5, 0.5, 1., 1., 1.);
    Some(match c {
        '▀' => &[(0., 0., 1., 0.5, 1.)],
        '▁' => &[(0., 0.875, 1., 1., 1.)],
        '▂' => &[(0., 0.75, 1., 1., 1.)],
        '▃' => &[(0., 0.625, 1., 1., 1.)],
        '▄' => &[(0., 0.5, 1., 1., 1.)],
        '▅' => &[(0., 0.375, 1., 1., 1.)],
        '▆' => &[(0., 0.25, 1., 1., 1.)],
        '▇' => &[(0., 0.125, 1., 1., 1.)],
        '█' => &[(0., 0., 1., 1., 1.)],
        '▉' => &[(0., 0., 0.875, 1., 1.)],
        '▊' => &[(0., 0., 0.75, 1., 1.)],
        '▋' => &[(0., 0., 0.625, 1., 1.)],
        '▌' => &[(0., 0., 0.5, 1., 1.)],
        '▍' => &[(0., 0., 0.375, 1., 1.)],
        '▎' => &[(0., 0., 0.25, 1., 1.)],
        '▏' => &[(0., 0., 0.125, 1., 1.)],
        '▐' => &[(0.5, 0., 1., 1., 1.)],
        '░' => &[(0., 0., 1., 1., 0.25)],
        '▒' => &[(0., 0., 1., 1., 0.5)],
        '▓' => &[(0., 0., 1., 1., 0.75)],
        '▔' => &[(0., 0., 1., 0.125, 1.)],
        '▕' => &[(0.875, 0., 1., 1., 1.)],
        '▖' => &[LL],
        '▗' => &[LR],
        '▘' => &[UL],
        '▙' => &[UL, LL, LR],
        '▚' => &[UL, LR],
        '▛' => &[UL, UR, LL],
        '▜' => &[UL, UR, LR],
        '▝' => &[UR],
        '▞' => &[UR, LL],
        '▟' => &[UR, LL, LR],
        _ => return None,
    })
}

/// A dashed line: (horizontal, weight, dashes).
fn dashes(c: char) -> Option<(bool, W, i32)> {
    Some(match c {
        '┄' => (true, L, 3),
        '┅' => (true, H, 3),
        '┆' => (false, L, 3),
        '┇' => (false, H, 3),
        '┈' => (true, L, 4),
        '┉' => (true, H, 4),
        '┊' => (false, L, 4),
        '┋' => (false, H, 4),
        '╌' => (true, L, 2),
        '╍' => (true, H, 2),
        '╎' => (false, L, 2),
        '╏' => (false, H, 2),
        _ => return None,
    })
}

/// A box-drawing character's arms: [up, right, down, left].
fn arms(c: char) -> Option<[W; 4]> {
    Some(match c {
        '─' => [N, L, N, L],
        '━' => [N, H, N, H],
        '│' => [L, N, L, N],
        '┃' => [H, N, H, N],
        '┌' => [N, L, L, N],
        '┍' => [N, H, L, N],
        '┎' => [N, L, H, N],
        '┏' => [N, H, H, N],
        '┐' => [N, N, L, L],
        '┑' => [N, N, L, H],
        '┒' => [N, N, H, L],
        '┓' => [N, N, H, H],
        '└' => [L, L, N, N],
        '┕' => [L, H, N, N],
        '┖' => [H, L, N, N],
        '┗' => [H, H, N, N],
        '┘' => [L, N, N, L],
        '┙' => [L, N, N, H],
        '┚' => [H, N, N, L],
        '┛' => [H, N, N, H],
        '├' => [L, L, L, N],
        '┝' => [L, H, L, N],
        '┞' => [H, L, L, N],
        '┟' => [L, L, H, N],
        '┠' => [H, L, H, N],
        '┡' => [H, H, L, N],
        '┢' => [L, H, H, N],
        '┣' => [H, H, H, N],
        '┤' => [L, N, L, L],
        '┥' => [L, N, L, H],
        '┦' => [H, N, L, L],
        '┧' => [L, N, H, L],
        '┨' => [H, N, H, L],
        '┩' => [H, N, L, H],
        '┪' => [L, N, H, H],
        '┫' => [H, N, H, H],
        '┬' => [N, L, L, L],
        '┭' => [N, L, L, H],
        '┮' => [N, H, L, L],
        '┯' => [N, H, L, H],
        '┰' => [N, L, H, L],
        '┱' => [N, L, H, H],
        '┲' => [N, H, H, L],
        '┳' => [N, H, H, H],
        '┴' => [L, L, N, L],
        '┵' => [L, L, N, H],
        '┶' => [L, H, N, L],
        '┷' => [L, H, N, H],
        '┸' => [H, L, N, L],
        '┹' => [H, L, N, H],
        '┺' => [H, H, N, L],
        '┻' => [H, H, N, H],
        '┼' => [L, L, L, L],
        '┽' => [L, L, L, H],
        '┾' => [L, H, L, L],
        '┿' => [L, H, L, H],
        '╀' => [H, L, L, L],
        '╁' => [L, L, H, L],
        '╂' => [H, L, H, L],
        '╃' => [H, L, L, H],
        '╄' => [H, H, L, L],
        '╅' => [L, L, H, H],
        '╆' => [L, H, H, L],
        '╇' => [H, H, L, H],
        '╈' => [L, H, H, H],
        '╉' => [H, L, H, H],
        '╊' => [H, H, H, L],
        '╋' => [H, H, H, H],
        '═' => [N, D, N, D],
        '║' => [D, N, D, N],
        '╒' => [N, D, L, N],
        '╓' => [N, L, D, N],
        '╔' => [N, D, D, N],
        '╕' => [N, N, L, D],
        '╖' => [N, N, D, L],
        '╗' => [N, N, D, D],
        '╘' => [L, D, N, N],
        '╙' => [D, L, N, N],
        '╚' => [D, D, N, N],
        '╛' => [L, N, N, D],
        '╜' => [D, N, N, L],
        '╝' => [D, N, N, D],
        '╞' => [L, D, L, N],
        '╟' => [D, L, D, N],
        '╠' => [D, D, D, N],
        '╡' => [L, N, L, D],
        '╢' => [D, N, D, L],
        '╣' => [D, N, D, D],
        '╤' => [N, D, L, D],
        '╥' => [N, L, D, L],
        '╦' => [N, D, D, D],
        '╧' => [L, D, N, D],
        '╨' => [D, L, N, L],
        '╩' => [D, D, N, D],
        '╪' => [L, D, L, D],
        '╫' => [D, L, D, L],
        '╬' => [D, D, D, D],
        '╴' => [N, N, N, L],
        '╵' => [L, N, N, N],
        '╶' => [N, L, N, N],
        '╷' => [N, N, L, N],
        '╸' => [N, N, N, H],
        '╹' => [H, N, N, N],
        '╺' => [N, H, N, N],
        '╻' => [N, N, H, N],
        '╼' => [N, H, N, L],
        '╽' => [L, N, H, N],
        '╾' => [N, L, N, H],
        '╿' => [H, N, L, N],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Cell = Cell {
        x0: 10,
        y0: 20,
        x1: 19,
        y1: 31,
    };

    /// `c` drawn in `CELL` with 1 px lines, as rows of `#` (filled) and `.`.
    fn art(c: char) -> String {
        let rects = rects(c, CELL, 1);
        let mut out = String::new();
        for y in CELL.y0..CELL.y1 {
            for x in CELL.x0..CELL.x1 {
                let hit = rects
                    .iter()
                    .any(|r| (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y));
                out.push(if hit { '#' } else { '.' });
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn every_drawn_char_has_rectangles_inside_its_cell() {
        for c in ('\u{2500}'..='\u{259F}').filter(|&c| drawn(c)) {
            let rects = rects(c, CELL, 2);
            assert!(!rects.is_empty(), "{c} draws something");
            for r in rects {
                assert!(
                    CELL.x0 <= r.x0 && r.x0 <= r.x1 && r.x1 <= CELL.x1,
                    "{c}: {r:?} inside the cell"
                );
                assert!(CELL.y0 <= r.y0 && r.y0 <= r.y1 && r.y1 <= CELL.y1, "{c}: {r:?}");
            }
        }
        for c in ['╭', '╮', '╯', '╰', '╱', '╲', '╳', 'a', '▢'] {
            assert!(!drawn(c), "{c} stays with the font");
        }
    }

    #[test]
    fn a_full_block_fills_the_cell_exactly_so_neighbours_meet() {
        assert_eq!(
            rects('█', CELL, 1),
            vec![Rect {
                x0: 10,
                y0: 20,
                x1: 19,
                y1: 31,
                alpha: 1.
            }]
        );
        assert_eq!(rects('░', CELL, 1)[0].alpha, 0.25);
        assert_eq!(art('▚'), "#####....\n".repeat(6) + &".....####\n".repeat(5));
    }

    #[test]
    fn lines_reach_every_edge_they_leave_by() {
        // A vertical line runs the cell's whole height, so rows join; a horizontal its width.
        assert_eq!(art('│'), "....#....\n".repeat(11));
        let across = art('┼');
        assert_eq!(across.lines().nth(5), Some("#########"));
        assert!(across.lines().all(|l| l.as_bytes()[4] == b'#'));
        assert_eq!(art('━').lines().filter(|l| *l == "#########").count(), 2);
        assert_eq!(
            art('┌'),
            ".........\n".repeat(5) + "....#####\n" + &"....#....\n".repeat(5)
        );
    }

    #[test]
    fn double_lines_turn_corners_and_meet_single_ones() {
        assert_eq!(
            art('╔'),
            ".........\n.........\n.........\n.........\n\
             ...######\n...#.....\n...#.####\n...#.#...\n...#.#...\n...#.#...\n...#.#...\n"
        );
        assert_eq!(
            art('╬'),
            "...#.#...\n...#.#...\n...#.#...\n...#.#...\n\
             ####.####\n.........\n####.####\n...#.#...\n...#.#...\n...#.#...\n...#.#...\n"
        );
        // A single line from one side stops at the double line it meets.
        assert_eq!(
            art('╟'),
            "...#.#...\n...#.#...\n...#.#...\n...#.#...\n...#.#...\n\
             ...#.####\n...#.#...\n...#.#...\n...#.#...\n...#.#...\n...#.#...\n"
        );
    }

    #[test]
    fn dashes_leave_gaps() {
        let row = art('┄').lines().nth(5).unwrap().to_string();
        assert_eq!(row.matches('#').count() + row.matches('.').count(), 9);
        assert_eq!(row.split('.').filter(|s| !s.is_empty()).count(), 3, "{row}");
    }
}
