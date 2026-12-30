//! The icons of Nova: `icons.txt`, read once. They have the code points of the icon font of Windows, which stands in for
//! those that are not in there.
use crate::{rect, Rect};
use std::collections::HashMap;
use std::sync::LazyLock;

/// The side of the square they are drawn in.
pub const GRID: f32 = 48.0;
/// Not in the font of Windows.
pub const TASKS: char = '\u{F0001}';
pub const REGISTRY: char = '\u{F0002}';

pub type Point = (f32, f32);
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Line(Point),
    Curve(Point, Point, Point),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub from: Point,
    pub segs: Vec<Seg>,
    pub closed: bool,
}
#[derive(Debug)]
pub struct Icon {
    pub lines: Vec<Figure>,
    /// Filled with the highlight colour.
    pub accent: Vec<Figure>,
    /// Filled with the colour of the lines.
    pub solid: Vec<Figure>,
}

/// How wide the lines are on the grid for an icon of this many pixels: thin ones would fade away in a small one.
pub fn weight(px: f32) -> f32 {
    3.4 - ((px - 16.0) / 16.0).clamp(0.0, 1.0)
}

pub fn icon(c: char) -> Option<&'static Icon> {
    static ALL: LazyLock<HashMap<char, Icon>> = LazyLock::new(|| read(include_str!("icons.txt")));
    ALL.get(&c)
}

fn read(text: &str) -> HashMap<char, Icon> {
    let mut all = HashMap::new();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let mut part = l.split('|').map(str::trim);
        let codes = part.next().unwrap_or_default();
        let [lines, accent, solid] = std::array::from_fn(|_| figures(part.next().unwrap_or_default()));
        let size = part.nth(1).and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let [lines, accent, solid] = [lines, accent, solid].map(|f| larger(f, size));
        for c in codes.split(' ').filter_map(|c| char::from_u32(u32::from_str_radix(c, 16).ok()?)) {
            all.insert(c, Icon { lines: lines.clone(), accent: accent.clone(), solid: solid.clone() });
        }
    }
    all
}

/// `k` times as large around the middle of the grid. The lines stay as wide as they are.
fn larger(mut all: Vec<Figure>, k: f32) -> Vec<Figure> {
    let to = |p: &mut Point| *p = (GRID / 2.0 + (p.0 - GRID / 2.0) * k, GRID / 2.0 + (p.1 - GRID / 2.0) * k);
    for f in &mut all {
        to(&mut f.from);
        for s in &mut f.segs {
            match s {
                Seg::Line(p) => to(p),
                Seg::Curve(a, b, p) => [a, b, p].into_iter().for_each(to),
            }
        }
    }
    all
}

/// An arc in curves of at most a quarter each. Degrees, clockwise from the top.
fn arc((x, y): Point, r: f32, from: f32, sweep: f32) -> Figure {
    let n = (sweep / 90.0).ceil().max(1.0);
    let step = (sweep / n).to_radians();
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let at = |a: f32| (x + r * a.sin(), y - r * a.cos());
    let segs = (0..n as usize).map(|i| {
        let (a, b) = (from.to_radians() + step * i as f32, from.to_radians() + step * (i + 1) as f32);
        let (p, q) = (at(a), at(b));
        Seg::Curve((p.0 + k * a.cos(), p.1 + k * a.sin()), (q.0 - k * b.cos(), q.1 - k * b.sin()), q)
    });
    Figure { from: at(from.to_radians()), segs: segs.collect(), closed: sweep >= 360.0 }
}

fn figures(path: &str) -> Vec<Figure> {
    let mut out: Vec<Figure> = vec![];
    let mut at = (0.0, 0.0);
    let starts: Vec<usize> = path.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()).map(|(i, _)| i).chain([path.len()]).collect();
    for w in starts.windows(2) {
        let n: Vec<f32> = path[w[0] + 1..w[1]].split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let kind = &path[w[0]..w[0] + 1];
        match (kind, &n[..]) {
            ("O", &[x, y, r]) => out.push(arc((x, y), r, 0.0, 360.0)),
            ("U", &[x, y, r, from, sweep]) => out.push(arc((x, y), r, from, sweep)),
            ("M", &[x, y]) => {
                at = (x, y);
                out.push(Figure { from: at, segs: vec![], closed: false });
            }
            _ => {
                let Some(f) = out.last_mut() else { continue };
                let was = at;
                let near = |c: Point, p: Point| (p.0 + (c.0 - p.0) * 2.0 / 3.0, p.1 + (c.1 - p.1) * 2.0 / 3.0);
                let seg = match (kind, &n[..]) {
                    ("Z", _) => {
                        f.closed = true;
                        continue;
                    }
                    ("L", &[x, y]) => Seg::Line((x, y)),
                    ("H", &[x]) => Seg::Line((x, was.1)),
                    ("V", &[y]) => Seg::Line((was.0, y)),
                    ("Q", &[cx, cy, x, y]) => Seg::Curve(near((cx, cy), was), near((cx, cy), (x, y)), (x, y)),
                    ("C", &[ax, ay, bx, by, x, y]) => Seg::Curve((ax, ay), (bx, by), (x, y)),
                    _ => continue,
                };
                at = match seg {
                    Seg::Line(p) | Seg::Curve(_, _, p) => p,
                };
                f.segs.push(seg);
            }
        }
    }
    out
}

impl Icon {
    /// Where its ink is on the grid, with lines of this width.
    pub fn ink(&self, weight: f32) -> Rect {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (figures, rim) in [(&self.lines, weight / 2.0), (&self.accent, 0.0), (&self.solid, 0.0)] {
            let mut grow = |p: Point| b = (b.0.min(p.0 - rim), b.1.min(p.1 - rim), b.2.max(p.0 + rim), b.3.max(p.1 + rim));
            for f in figures {
                let mut at = f.from;
                grow(at);
                for s in &f.segs {
                    match *s {
                        Seg::Line(p) => at = p,
                        Seg::Curve(a, c, p) => {
                            for i in 1..16 {
                                let t = i as f32 / 16.0;
                                let u = 1.0 - t;
                                let mix = |w: f32, x: f32, y: f32, z: f32| u * u * u * w + 3.0 * u * u * t * x + 3.0 * u * t * t * y + t * t * t * z;
                                grow((mix(at.0, a.0, c.0, p.0), mix(at.1, a.1, c.1, p.1)));
                            }
                            at = p;
                        }
                    }
                    grow(at);
                }
            }
        }
        rect(b.0, b.1, b.2 - b.0, b.3 - b.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slip in the table would leave a hole in the interface without a word.
    #[test]
    fn every_line_of_the_table_is_an_icon_on_the_grid() {
        let mut seen = std::collections::HashSet::new();
        for l in include_str!("icons.txt").lines().filter(|l| !l.starts_with('#')) {
            let part: Vec<&str> = l.split('|').map(str::trim).collect();
            assert_eq!(part.len(), 6, "{l}");
            for p in &part[1..4] {
                let letters = p.chars().filter(|c| c.is_ascii_alphabetic());
                let (want, got) = letters.fold((0, 0), |(w, g), c| (w + usize::from(c != 'Z'), g + usize::from("OU".contains(c)) + usize::from(c == 'M')));
                let f = figures(p);
                assert_eq!(f.len(), got, "{l}");
                let segs: usize = f.iter().map(|f| f.segs.len()).sum();
                assert!(segs + p.matches('M').count() >= want - p.matches('O').count() - p.matches('U').count(), "{l}");
            }
            for c in part[0].split(' ') {
                let c = char::from_u32(u32::from_str_radix(c, 16).unwrap()).unwrap();
                assert!(seen.insert(c), "{l}");
                let ink = icon(c).unwrap().ink(3.4);
                assert!(ink.x >= -0.5 && ink.y >= -0.5 && ink.right() <= 48.5 && ink.bottom() <= 48.5 && ink.w > 3.0 && ink.h > 3.0, "{l}: {ink:?}");
            }
        }
        assert!(seen.contains(&TASKS) && seen.contains(&REGISTRY));
    }
    #[test]
    fn a_circle_is_round() {
        let b = Icon { lines: vec![], accent: figures("O24 24 10"), solid: vec![] }.ink(0.0);
        assert!((b.x - 14.0).abs() < 0.02 && (b.w - 20.0).abs() < 0.02 && (b.h - 20.0).abs() < 0.02, "{b:?}");
    }
}
