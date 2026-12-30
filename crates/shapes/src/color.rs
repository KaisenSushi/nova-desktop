//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

/// What the icons of apps lie on, if they do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// Top and bottom.
    pub fill: (Color, Color),
    pub ink: Color,
    pub edge: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    /// The light on the edge of liquid glass, where it falls on it. The rim is the other side.
    pub shine: Option<Color>,
    pub plate: Option<Plate>,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

/// The colours the others are made from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Main {
    pub glass: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
}
impl Main {
    /// Those of Nova.
    pub const fn new(dark: bool) -> Main {
        if dark {
            Main { glass: rgb(0), border: rgb(0x242424), text: rgb(0xffffff), muted: rgb(0x9a9a9a) }
        } else {
            Main { glass: rgb(0xffffff), border: rgb(0xdcdcdc), text: rgb(0), muted: rgb(0x5c5c5c) }
        }
    }
}

/// `c`, moved towards `to` until it can be read on `on`.
fn legible(mut c: Color, to: Color, on: Color, least: f32) -> Color {
    for _ in 0..20 {
        if c.contrast(on) >= least {
            return c;
        }
        c = c.mix(to, 0.12);
    }
    to
}

/// Black and white, but not the same as those of texts: icons that stand on a highlight are told apart by it, see `Painter::highlight`.
const NEAR_BLACK: Color = Color { r: 0.001, g: 0.001, b: 0.001, a: 1.0 };
const NEAR_WHITE: Color = Color { r: 0.999, g: 0.999, b: 0.999, a: 1.0 };

impl Palette {
    /// Liquid glass: clearer, a little lit from above, and with light on its edge instead of a line around it.
    pub fn liquid(accent: Color, strength: f32, main: &Main) -> Self {
        let p = Self::new(accent, 0.3 + (strength.clamp(0.3, 0.95) - 0.3) * 0.4, main);
        let top = p.tint.0;
        let (shine, rim, lit) = if p.dark { (0.85, Color::WHITE.alpha(0.2), 0.03) } else { (1.0, Color::BLACK.alpha(0.1), 0.5) };
        let top = Color { a: top.a, ..top.mix(Color::WHITE, lit) };
        let worst = if p.dark { Color::WHITE } else { Color::BLACK }.mix(top.alpha(1.0), top.a);
        Self { tint: (top, p.tint.1), dim: legible(p.dim, p.text, worst, 4.5), rim, shine: Some(Color::WHITE.alpha(shine)), ..p }
    }
    /// What was chosen is kept as long as it can be read, whatever lies behind the glass.
    pub fn new(accent: Color, strength: f32, main: &Main) -> Self {
        let Main { glass, border, .. } = *main;
        // Clearer than this, and text is lost over a picture of the other brightness.
        let strength = 1.0 - (1.0 - strength.clamp(0.3, 0.95)) * 0.62;
        let ink = if glass.contrast(Color::WHITE) >= glass.contrast(Color::BLACK) { Color::WHITE } else { Color::BLACK };
        let text = if main.text.contrast(glass) >= 4.5 { main.text } else { ink };
        // The glass over the worst that can be behind it.
        let worst = if text.luminance() > glass.luminance() { Color::WHITE } else { Color::BLACK }.mix(glass, strength);
        let white = ink == Color::BLACK;
        let accent = legible(accent, text, glass, if white { 4.5 } else { 3.0 });
        let sign = |hex| legible(rgb(hex), text, glass, 3.0);
        Self {
            dark: !white,
            text,
            dim: legible(main.muted, text, worst, 4.5),
            faint: text.alpha(0.55),
            card: text.alpha(if white { 0.04 } else { 0.065 }),
            track: text.alpha(if white { 0.08 } else { 0.12 }),
            well: text.alpha(if white { 0.055 } else { 0.065 }),
            raised: if white { Color::WHITE.alpha(0.88) } else { text.alpha(0.17) },
            // Between the two, so that it shows on a highlight as well.
            glow: text.mix(glass, 0.5).alpha(if white { 0.09 } else { 0.13 }),
            line: border,
            accent,
            on_accent: if accent.contrast(Color::BLACK) >= accent.contrast(Color::WHITE) { NEAR_BLACK } else { NEAR_WHITE },
            tint: (glass.alpha(strength), glass.alpha(strength)),
            solid: glass,
            rim: border,
            shine: None,
            plate: None,
            good: sign(if white { 0x16a34a } else { 0x4ade80 }),
            warn: sign(if white { 0xb45309 } else { 0xfbbf24 }),
            bad: sign(if white { 0xdc2626 } else { 0xf87171 }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7, &Main::new(dark));
                assert!(p.text.contrast(p.solid) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
    #[test]
    fn text_is_readable_over_a_white_and_a_black_wallpaper() {
        for (dark, own) in [(true, Color::WHITE), (false, Color::BLACK)] {
            for (strength, make) in [0.3, 0.5, 0.7, 0.95].into_iter().flat_map(|s| [(s, Palette::new as fn(_, _, &_) -> _), (s, Palette::liquid)]) {
                let p: Palette = make(own, strength, &Main::new(dark));
                for wall in [Color::WHITE, Color::BLACK] {
                    let behind = wall.mix(p.tint.0.alpha(1.0), p.tint.0.a);
                    assert!(p.text.contrast(behind) >= 4.5 && p.dim.contrast(behind) >= 4.49, "dark {dark}, {strength}, over {}", wall.hex());
                }
            }
            let p = Palette::new(own, 0.74, &Main::new(dark));
            assert_eq!((p.dim, p.accent, p.text), (Main::new(dark).muted, own, own), "Nova's own colours stay as they are");
        }
    }
    #[test]
    fn colours_that_cannot_be_read_are_not_taken() {
        let same = Main { glass: rgb(0x101010), border: rgb(0x101010), text: rgb(0x111111), muted: rgb(0x101010) };
        let p = Palette::new(rgb(0x050505), 0.7, &same);
        assert!(p.text.contrast(p.solid) > 4.5 && p.dim.contrast(p.solid) > 4.5 && p.accent.contrast(p.solid) >= 3.0);
        let red = Palette::new(Color::WHITE, 0.7, &Main { glass: rgb(0xdc2626), ..same });
        assert!([red.good, red.warn, red.bad].iter().all(|c| c.contrast(red.solid) >= 3.0));
        assert!(!Palette::new(Color::WHITE, 0.7, &Main { glass: rgb(0xffe0f0), ..same }).dark, "light glass is light, whatever the theme is called");
    }
}
