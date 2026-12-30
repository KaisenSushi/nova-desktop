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
        let plate = src.plate(inside);
        let n = w.max(h);
        let size = n as f32;
        // A plate becomes the tile. Anything else lies on it.
        let share = if plate.is_some() { 1.0 - 2.0 * MARGIN } else { SIGN };
        let k = (inside.2 - inside.0).max(inside.3 - inside.1) / (size * share);
        let mid = ((inside.0 + inside.2) / 2.0, (inside.1 + inside.3) / 2.0);
        let tones = src.tones(inside);
        let round = plate.is_some() && src.round(inside);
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
                    c = over(c, self.sign(s, plate.map(|p| p.0.mix(p.1, ((at.1 - inside.1) / (inside.3 - inside.1)).clamp(0.0, 1.0))), tones));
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
    /// What a pixel of the picture becomes. `plate`: the colour of its background there.
    fn sign(&self, s: Color, plate: Option<Color>, (low, high): (f32, f32)) -> Color {
        let mut much = s.a;
        if let Some(p) = plate {
            let far = ((s.r - p.r).powi(2) + (s.g - p.g).powi(2) + (s.b - p.b).powi(2)).sqrt();
            much *= ((far - 0.10) / 0.22).clamp(0.0, 1.0);
        }
        if self.style == Icons::Dark {
            // A white sign on a colour becomes that colour on black; others stay as they are.
            let c = match plate {
                Some(p) if spread(p) > 0.15 && spread(s) < 0.18 => p.mix(Color::WHITE, 0.12),
                Some(_) if light(s) < 0.25 => Color::WHITE,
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
    fn plate(&self, b: Bounds) -> Option<(Color, Color)> {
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
        (sign * 100 > all * 3 && sign * 100 < all * 78).then_some((t, u))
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
}
