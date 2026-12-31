//! App icons that look like one set: the sign in each of them, on a tile of the same size and shape.
use crate::color::{rgb, Color, Palette, Plate};
use crate::config::Icons;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    style: Icons,
    pub plate: Plate,
}
/// How round a tile is, and how much of its place it leaves free at each side, as parts of that.
pub const ROUND: f32 = 0.25;
pub const MARGIN: f32 = 0.03;
/// How large a sign without a plate of its own is on it.
pub const SIGN: f32 = 0.66;

impl Tile {
    pub fn new(style: Icons, p: &Palette) -> Option<Tile> {
        let (fill, ink, edge) = match style {
            Icons::Original => return None,
            Icons::Dark => ((rgb(0x2c2c30), rgb(0x151517)), Color::WHITE, Color::WHITE.alpha(0.14)),
            Icons::Clear if p.dark => ((Color::WHITE.alpha(0.24), Color::WHITE.alpha(0.12)), Color::WHITE, Color::WHITE.alpha(0.42)),
            Icons::Clear => ((Color::WHITE.alpha(0.8), Color::WHITE.alpha(0.5)), rgb(0x1c1c1e), Color::WHITE),
            Icons::Tinted => ((p.accent.mix(Color::WHITE, 0.14), p.accent), p.on_accent, Color::WHITE.alpha(0.3)),
        };
        Some(Tile { style, plate: Plate { fill, ink, edge } })
    }
    /// The picture of an app, premultiplied BGRA, on this tile: `n` by `n` of the same.
    pub fn dress(&self, w: usize, h: usize, bgra: &[u8]) -> Option<(usize, Vec<u8>)> {
        if w == 0 || h == 0 || bgra.len() != w * h * 4 {
            return None;
        }
        let src = Picture { w, h, bgra };
        let inside = src.bounds()?;
        let round = src.round(inside);
        let plate = src.plate(inside, round);
        // A white sign takes the colour of its plate, if it has none of its own and that one can be seen on black.
        let dye = plate.is_some_and(|(t, u)| {
            let p = t.mix(u, 0.5);
            spread(p) > 0.15 && p.r.max(p.g).max(p.b) >= 0.5 && !src.coloured(inside, (t, u), round)
        });
        let n = w.max(h);
        let size = n as f32;
        // A plate becomes the tile. Anything else lies on it.
        let share = if plate.is_some() { 1.0 - 2.0 * MARGIN } else { SIGN };
        let k = (inside.2 - inside.0).max(inside.3 - inside.1) / (size * share);
        let mid = ((inside.0 + inside.2) / 2.0, (inside.1 + inside.3) / 2.0);
        let tones = src.tones(inside);
        let mut out = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (cover, rim) = shape(px, py, size);
                if cover <= 0.0 {
                    continue;
                }
                let down = py / size;
                let mut c = over(self.plate.fill.0.mix(self.plate.fill.1, down), self.plate.edge.alpha(self.plate.edge.a * rim * (1.0 - 0.75 * down)));
                let at = (mid.0 + (px - size / 2.0) * k, mid.1 + (py - size / 2.0) * k);
                if let Some(s) = src.at(at, k).filter(|_| plate.is_none() || !src.rim(at, inside, round)) {
                    c = over(c, self.sign(s, plate.map(|p| p.0.mix(p.1, ((at.1 - inside.1) / (inside.3 - inside.1)).clamp(0.0, 1.0))), dye, tones));
                }
                let a = c.a * cover;
                let i = (y * n + x) * 4;
                for (o, v) in out[i..i + 4].iter_mut().zip([c.b * a, c.g * a, c.r * a, a]) {
                    *o = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
        Some((n, out))
    }
    /// What a pixel of the picture becomes. `plate`: the colour of its background there. `dye`: the sign takes that colour.
    fn sign(&self, s: Color, plate: Option<Color>, dye: bool, (low, high): (f32, f32)) -> Color {
        let mut much = s.a;
        if let Some(p) = plate {
            much *= ((far(s, p) - 0.10) / 0.22).clamp(0.0, 1.0);
        }
        if self.style == Icons::Dark {
            // A white sign on a colour becomes that colour on black; others stay as they are.
            let c = match plate {
                Some(p) if dye => p.mix(Color::WHITE, 0.12),
                // Black on something light. On a dark plate it is only the soft edge of a light sign, unless nothing there is lighter than the plate.
                Some(p) if light(s) < 0.25 && (light(p) >= 0.25 || (spread(s) < 0.18 && high < light(p) + 0.1 && light(p) - light(s) > 0.12)) => Color::WHITE,
                _ => s,
            };
            return Color { a: much, ..c };
        }
        // Light and shade stay to be seen, but it is one colour.
        let tone = if plate.is_some() || high - low < 0.12 {
            1.0
        } else {
            let t = ((light(s) - low) / (high - low)).clamp(0.0, 1.0);
            // Dark ink where the picture is dark, or it would look like a negative.
            0.4 + 0.6 * if light(self.plate.ink) < 0.5 { 1.0 - t } else { t }
        };
        self.plate.ink.alpha(much * tone)
    }
}

fn light(c: Color) -> f32 {
    0.3 * c.r + 0.59 * c.g + 0.11 * c.b
}
fn spread(c: Color) -> f32 {
    c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)
}
fn far(a: Color, b: Color) -> f32 {
    ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt()
}
fn over(under: Color, c: Color) -> Color {
    let a = c.a + under.a * (1.0 - c.a);
    if a <= 0.0 {
        return under;
    }
    let m = |u: f32, v: f32| (v * c.a + u * under.a * (1.0 - c.a)) / a;
    Color { r: m(under.r, c.r), g: m(under.g, c.g), b: m(under.b, c.b), a }
}
/// How much of a pixel is on the tile, and how much of its edge is there.
fn shape(x: f32, y: f32, size: f32) -> (f32, f32) {
    let half = size * (0.5 - MARGIN);
    let r = size * ROUND;
    let (qx, qy) = ((x - size / 2.0).abs() - half + r, (y - size / 2.0).abs() - half + r);
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    let line = (size / 48.0).max(1.0);
    ((0.5 - d).clamp(0.0, 1.0), (1.0 - (d + line * 0.7).abs() / line).clamp(0.0, 1.0))
}

struct Picture<'a> {
    w: usize,
    h: usize,
    bgra: &'a [u8],
}
type Bounds = (f32, f32, f32, f32);
impl Picture<'_> {
    /// Not premultiplied.
    fn pixel(&self, x: usize, y: usize) -> Color {
        let p = &self.bgra[(y * self.w + x) * 4..][..4];
        let a = f32::from(p[3]) / 255.0;
        let v = |i: usize| if a > 0.0 { (f32::from(p[i]) / 255.0 / a).min(1.0) } else { 0.0 };
        Color { r: v(2), g: v(1), b: v(0), a }
    }
    /// The mean of what lies under a pixel `k` times as large.
    fn at(&self, (x, y): (f32, f32), k: f32) -> Option<Color> {
        let reach = (k / 2.0).max(0.5);
        let (mut sum, mut all) = ([0.0f32; 4], 0.0);
        for py in (y - reach).floor() as i32..=(y + reach).floor() as i32 {
            for px in (x - reach).floor() as i32..=(x + reach).floor() as i32 {
                let part = |c: f32, p: i32| ((c + reach).min(p as f32 + 1.0) - (c - reach).max(p as f32)).max(0.0);
                let w = part(x, px) * part(y, py);
                all += w;
                if w > 0.0 && px >= 0 && py >= 0 && (px as usize) < self.w && (py as usize) < self.h {
                    let c = self.pixel(px as usize, py as usize);
                    sum = [sum[0] + c.r * c.a * w, sum[1] + c.g * c.a * w, sum[2] + c.b * c.a * w, sum[3] + c.a * w];
                }
            }
        }
        (sum[3] > 0.001).then(|| Color { r: sum[0] / sum[3], g: sum[1] / sum[3], b: sum[2] / sum[3], a: sum[3] / all })
    }
    /// Is it a disc, with nothing in its corners?
    fn round(&self, b: Bounds) -> bool {
        [(0.09, 0.09), (0.91, 0.09), (0.09, 0.91), (0.91, 0.91)].iter().all(|(x, y)| {
            self.pixel(((b.0 + x * (b.2 - b.0)) as usize).min(self.w - 1), ((b.1 + y * (b.3 - b.1)) as usize).min(self.h - 1)).a < 0.5
        })
    }
    /// The edge of a plate, with a frame or the last of its colour: no part of the sign.
    fn rim(&self, (x, y): (f32, f32), b: Bounds, round: bool) -> bool {
        let (u, v) = (((x - b.0) / (b.2 - b.0) - 0.5).abs(), ((y - b.1) / (b.3 - b.1) - 0.5).abs());
        if round { u.hypot(v) > 0.44 } else { u.max(v) > 0.445 }
    }
    /// Where there is anything.
    fn bounds(&self) -> Option<Bounds> {
        let mut b = (self.w, self.h, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.bgra[(y * self.w + x) * 4 + 3] > 40 {
                    b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
                }
            }
        }
        (b.2 > b.0 + 2 && b.3 > b.1 + 2).then_some((b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32))
    }
    /// The colours at the top and at the bottom of its background, if it has one that a sign stands on.
    fn plate(&self, b: Bounds, round: bool) -> Option<(Color, Color)> {
        let (w, h) = (b.2 - b.0, b.3 - b.1);
        if !(0.85..=1.18).contains(&(w / h)) {
            return None;
        }
        let spot = |x: f32, y: f32| self.pixel(((b.0 + x * w) as usize).min(self.w - 1), ((b.1 + y * h) as usize).min(self.h - 1));
        // Along the four sides, a little inside, and away from the corners, which may be round.
        let side = |i: usize| 0.34 + 0.32 * i as f32 / 8.0;
        let mean = |v: &[Color]| {
            let n = v.len() as f32;
            v.iter().fold(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, |s, c| Color { r: s.r + c.r / n, g: s.g + c.g / n, b: s.b + c.b / n, a: s.a + c.a / n })
        };
        let row = |y: f32| (0..9).map(|i| spot(side(i), y)).collect::<Vec<_>>();
        let (top, bottom) = (row(0.07), row(0.93));
        let sides: Vec<_> = (0..9).flat_map(|i| [(spot(0.07, side(i)), side(i)), (spot(0.93, side(i)), side(i))]).collect();
        let (t, u) = (mean(&top), mean(&bottom));
        let near = |c: &Color, to: Color| c.a > 0.9 && (c.r - to.r).abs() + (c.g - to.g).abs() + (c.b - to.b).abs() < 0.34;
        let even = top.iter().filter(|c| near(c, t)).count() + bottom.iter().filter(|c| near(c, u)).count() + sides.iter().filter(|(c, y)| near(c, t.mix(u, *y))).count();
        if even < 32 {
            return None;
        }
        // And there is a sign on it, neither lost nor all of it.
        let (mut sign, mut all) = (0, 0);
        for y in 0..24 {
            for x in 0..24 {
                let (fx, fy) = (0.1 + 0.8 * x as f32 / 23.0, 0.1 + 0.8 * y as f32 / 23.0);
                all += 1;
                sign += usize::from(!near(&spot(fx, fy), t.mix(u, fy)));
            }
        }
        // More than half of a disc is no sign: that is a disc with a thick ring.
        if sign * 100 <= all * 3 || sign * 100 >= all * if round { 50 } else { 78 } {
            return None;
        }
        // The edge of a round plate is cut off, so nothing may be drawn there: no ring, and no corners of a hexagon.
        let other = (0..72)
            .map(|i| i as f32 * std::f32::consts::PI / 36.0)
            .filter(|a| {
                let (y, x) = a.sin_cos();
                let edge = (0..6).map(|i| 0.5 - 0.01 * i as f32).map(|r| spot(0.5 + r * x, 0.5 + r * y)).find(|c| c.a > 0.9);
                edge.is_none_or(|c| !near(&c, t.mix(u, 0.5 + 0.47 * y)))
            })
            .count();
        (!round || other <= 12).then_some((t, u))
    }
    /// Are there areas of another colour on its plate? The soft edge of a white sign is none.
    fn coloured(&self, b: Bounds, (t, u): (Color, Color), round: bool) -> bool {
        let (mut own, mut all) = (0, 0);
        for y in b.1 as usize..b.3 as usize - 1 {
            for x in b.0 as usize..b.2 as usize - 1 {
                let at = (x as f32 + 0.5, y as f32 + 0.5);
                if self.rim(at, b, round) {
                    continue;
                }
                all += 1;
                let (c, p) = (self.pixel(x, y), t.mix(u, (at.1 - b.1) / (b.3 - b.1)));
                let flat = far(c, self.pixel(x + 1, y)) < 0.06 && far(c, self.pixel(x, y + 1)) < 0.06;
                // The soft edge of a white or black sign lies between the plate and that; any other colour is its own.
                let apart = |e: Color| {
                    let d = (e.r - p.r, e.g - p.g, e.b - p.b);
                    let long = (d.0 * d.0 + d.1 * d.1 + d.2 * d.2).max(1e-6);
                    let k = (((c.r - p.r) * d.0 + (c.g - p.g) * d.1 + (c.b - p.b) * d.2) / long).clamp(0.0, 1.0);
                    far(c, p.mix(e, k)) > 0.2
                };
                let real = flat || (apart(Color::WHITE) && apart(Color::BLACK));
                own += usize::from(real && c.a > 0.9 && spread(c) >= 0.18 && far(c, p) > 0.2);
            }
        }
        own * 50 > all
    }
    /// The darkest and the lightest of it, without the few outermost.
    fn tones(&self, b: Bounds) -> (f32, f32) {
        let mut v: Vec<f32> = vec![];
        for y in b.1 as usize..b.3 as usize {
            v.extend((b.0 as usize..b.2 as usize).map(|x| self.pixel(x, y)).filter(|c| c.a > 0.5).map(light));
        }
        v.sort_by(f32::total_cmp);
        if v.is_empty() { (0.0, 1.0) } else { (v[v.len() / 20], v[v.len() - 1 - v.len() / 20]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Main;
    fn picture(f: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        (0..64 * 64).flat_map(|i| f(i % 64, i / 64)).collect()
    }
    fn at(p: &[u8], x: usize, y: usize) -> [u8; 4] {
        p[(y * 64 + x) * 4..][..4].try_into().unwrap()
    }
    fn tile(style: Icons, dark: bool) -> Tile {
        Tile::new(style, &Palette::new(if dark { Color::WHITE } else { Color::BLACK }, 0.8, &Main::new(dark))).unwrap()
    }
    /// A white square on blue, as many apps have it.
    fn on_blue() -> Vec<u8> {
        picture(|x, y| if (24..40).contains(&x) && (24..40).contains(&y) { [255; 4] } else { [220, 90, 30, 255] })
    }
    #[test]
    fn a_plate_becomes_the_tile() {
        let (n, p) = tile(Icons::Tinted, true).dress(64, 64, &on_blue()).unwrap();
        assert_eq!(n, 64);
        // White is the highlight of the black theme: a black sign on a white tile.
        assert!(at(&p, 32, 32)[1] < 20 && at(&p, 12, 32)[1] > 235, "{:?} {:?}", at(&p, 32, 32), at(&p, 12, 32));
        assert_eq!((at(&p, 0, 0)[3], at(&p, 32, 32)[3]), (0, 255), "round corners");
        let (_, p) = tile(Icons::Dark, true).dress(64, 64, &on_blue()).unwrap();
        assert!(at(&p, 32, 32)[0] > 180 && at(&p, 32, 32)[2] < 90, "blue on black");
        assert!(at(&p, 12, 32).iter().take(3).all(|v| *v < 60));
    }
    #[test]
    fn clear_lets_what_is_behind_through() {
        let (_, p) = tile(Icons::Clear, true).dress(64, 64, &on_blue()).unwrap();
        assert!(at(&p, 12, 32)[3] < 80 && at(&p, 32, 32)[3] > 240);
        let (_, p) = tile(Icons::Clear, false).dress(64, 64, &on_blue()).unwrap();
        assert!(at(&p, 32, 32)[1] < 60, "a dark sign on white glass");
    }
    #[test]
    fn a_sign_without_a_plate_lies_on_the_tile_and_keeps_its_shades() {
        // A disc, light above and dark below.
        let disc = picture(|x, y| if (x as f32 - 31.5).hypot(y as f32 - 31.5) < 31.0 { if y < 32 { [230, 230, 230, 255] } else { [40, 40, 40, 255] } } else { [0; 4] });
        let (_, p) = tile(Icons::Clear, true).dress(64, 64, &disc).unwrap();
        assert!(at(&p, 32, 20)[1] > at(&p, 32, 44)[1] + 30);
        assert!(at(&p, 6, 32)[3] < 80, "smaller than the tile");
        let (_, p) = tile(Icons::Tinted, true).dress(64, 64, &disc).unwrap();
        assert!(at(&p, 32, 20)[1] > at(&p, 32, 44)[1] + 30, "no negative in dark ink");
    }
    #[test]
    fn nothing_is_left_of_the_edge_of_a_round_plate() {
        let logo = picture(|x, y| {
            let d = (x as f32 - 31.5).hypot(y as f32 - 31.5);
            if d < 12.0 { [255; 4] } else if d < 30.0 { [90, 200, 40, 255] } else if d < 32.0 { [120, 230, 90, 120] } else { [0; 4] }
        });
        let (_, p) = tile(Icons::Tinted, true).dress(64, 64, &logo).unwrap();
        assert!(at(&p, 32, 32)[1] < 20 && (3..18).all(|x| at(&p, x, 32)[1] > 215), "{:?}", (3..18).map(|x| at(&p, x, 32)[1]).collect::<Vec<_>>());
    }
    #[test]
    fn whatever_comes_it_does_not_break() {
        let t = tile(Icons::Tinted, false);
        assert!(t.dress(64, 64, &vec![0; 64 * 64 * 4]).is_none() && t.dress(0, 0, &[]).is_none() && t.dress(9, 9, &[1, 2]).is_none());
        for (w, h) in [(16, 16), (64, 20), (5, 48)] {
            let px: Vec<u8> = (0..w * h * 4).map(|i| (i * 37 % 251) as u8).collect();
            let (n, p) = t.dress(w, h, &px).unwrap();
            assert_eq!((n, p.len()), (w.max(h), w.max(h) * w.max(h) * 4));
        }
        assert!(Tile::new(Icons::Original, &Palette::new(Color::WHITE, 0.8, &Main::new(true))).is_none());
    }

    /// A drawing at any size with soft edges. `f` gives red, green and blue; both sides run from 0 to 1.
    fn drawn(n: usize, f: impl Fn(f32, f32) -> Option<[u8; 3]>) -> Vec<u8> {
        let mut out = vec![];
        for i in 0..n * n {
            let mut sum = [0u32; 4];
            for j in 0..64 {
                let place = |p: usize, q: usize| (p as f32 + (q as f32 + 0.5) / 8.0) / n as f32;
                if let Some([r, g, b]) = f(place(i % n, j % 8), place(i / n, j / 8)) {
                    for (s, v) in sum.iter_mut().zip([b, g, r, 255]) {
                        *s += u32::from(v);
                    }
                }
            }
            out.extend(sum.map(|v| (v / 64) as u8));
        }
        out
    }
    fn dark(n: usize, f: impl Fn(f32, f32) -> Option<[u8; 3]>) -> Vec<u8> {
        tile(Icons::Dark, true).dress(n, n, &drawn(n, f)).unwrap().1
    }
    /// Blue, green, red.
    fn spot(p: &[u8], n: usize, x: f32, y: f32) -> [u8; 3] {
        p[((y * n as f32) as usize * n + (x * n as f32) as usize) * 4..][..3].try_into().unwrap()
    }
    /// The most there is of a colour in the middle: 0 is blue, 2 is red.
    fn most(p: &[u8], n: usize, colour: usize) -> u8 {
        let inner = n / 5 + 1..n * 4 / 5;
        inner.clone().flat_map(|y| inner.clone().map(move |x| (y * n + x) * 4 + colour)).map(|i| p[i]).max().unwrap()
    }
    fn off(x: f32, y: f32) -> f32 {
        (x - 0.5).hypot(y - 0.5)
    }
    fn square(x: f32, y: f32) -> bool {
        (x - 0.5).abs().max((y - 0.5).abs()) < 0.13
    }
    /// How far inside a hexagon.
    fn hexagon(x: f32, y: f32) -> f32 {
        let (u, v) = ((x - 0.5).abs(), (y - 0.5).abs());
        0.5 - (v / 0.866).max(u + v * 0.5 / 0.866)
    }
    #[test]
    fn a_ring_and_a_hexagon_are_no_plates() {
        const INK: [u8; 3] = [20; 3];
        for n in [32, 40, 48, 64] {
            let p = dark(n, |x, y| (off(x, y) < 0.5).then(|| if off(x, y) > 0.47 || square(x, y) { [255; 3] } else { INK }));
            let ring = (n / 10 + 1..n * 36 / 100).map(|x| p[(n / 2 * n + x) * 4 + 2]).max().unwrap();
            assert!(ring > 120 && spot(&p, n, 0.5, 0.32)[2] < 28, "{n}: {ring}");
            let p = dark(n, |x, y| (hexagon(x, y) > 0.0).then(|| if square(x, y) { INK } else { [255; 3] }));
            assert!(spot(&p, n, 0.5, 0.32)[2] > 240 && spot(&p, n, 0.5, 0.5)[2] < 60, "{n}: white");
            let p = dark(n, |x, y| (hexagon(x, y) > 0.0).then(|| if hexagon(x, y) < 0.1 || square(x, y) { [255; 3] } else { INK }));
            assert!(spot(&p, n, 0.5, 0.32)[2] < 60 && spot(&p, n, 0.5, 0.5)[2] > 240, "{n}: dark with a border");
        }
    }
    #[test]
    fn only_a_white_sign_takes_the_colour_of_its_plate() {
        for n in [32, 40, 48, 64] {
            // Like Chromium: a white ring round a blue middle.
            let p = dark(n, |x, y| (off(x, y) < 0.5).then(|| if off(x, y) < 0.19 { [26, 115, 232] } else if off(x, y) < 0.25 { [255; 3] } else { [11, 42, 92] }));
            let mid = spot(&p, n, 0.5, 0.5);
            assert!(most(&p, n, 2) > 230 && mid[0] > 200 && mid[2] < 60, "{n}: {mid:?}");
            let p = dark(n, |x, y| (off(x, y) < 0.5).then(|| if square(x, y) { [255; 3] } else { [88, 101, 242] }));
            assert!(most(&p, n, 2) < 120, "{n}: white specks round the sign");
            let p = dark(n, |x, y| (off(x, y) < 0.5).then(|| if square(x, y) { [20; 3] } else { [30, 215, 96] }));
            assert!(most(&p, n, 2) < 70, "{n}: white lines along a black sign");
            let p = dark(n, |x, y| Some(if square(x, y) { [255; 3] } else { [204, 0, 0] }));
            assert!(most(&p, n, 2) > 190 && most(&p, n, 0) < 60, "{n}: a deep red stays");
            let p = dark(n, |x, y| Some(if [0.1, 0.2, 0.3].iter().any(|r| (off(x, y) - r).abs() < 0.0175) { [255, 205, 0] } else { [0, 100, 220] }));
            assert!(most(&p, n, 2) > 150, "{n}: thin yellow lines stay");
        }
    }
    #[test]
    fn a_sign_on_a_dark_plate_has_no_white_edge() {
        for n in [32, 40, 48, 64] {
            let p = dark(n, |x, y| Some(if off(x, y) < 0.25 { [245, 130, 20] } else { [34; 3] }));
            assert!(most(&p, n, 0) < 60 && most(&p, n, 2) > 230, "{n}");
            let p = dark(n, |x, y| Some(if square(x, y) { [0; 3] } else { [120, 0, 0] }));
            assert!(spot(&p, n, 0.5, 0.5)[2] > 200, "{n}: a black sign on dark red");
        }
    }
}
