//! Drawing on a screenshot: a picture, and strokes on it that can be taken back.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    /// Colours what is there and leaves it readable.
    Marker,
    Arrow,
    Box,
    /// Makes squares of what nobody should read.
    Blur,
}
impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Pen, Tool::Marker, Tool::Arrow, Tool::Box, Tool::Blur];
}

#[derive(Clone)]
struct Stroke {
    tool: Tool,
    /// Blue, green, red, as in the picture.
    colour: [u8; 3],
    /// Half as wide as the line.
    r: f32,
    points: Vec<(f32, f32)>,
}

/// Left, top, right, bottom, in pixels of the picture.
pub type Area = (usize, usize, usize, usize);

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// As it came, with all finished strokes, and with the one that is being drawn. BGRA.
    first: Vec<u8>,
    base: Vec<u8>,
    view: Vec<u8>,
    /// How much of the stroke being drawn is on each pixel.
    mask: Vec<u8>,
    done: Vec<Stroke>,
    now: Option<(Stroke, Area)>,
}

const NOWHERE: Area = (usize::MAX, usize::MAX, 0, 0);
fn both(a: Area, b: Area) -> Area {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

impl Canvas {
    pub fn new(w: usize, h: usize, bgra: Vec<u8>) -> Option<Canvas> {
        (w > 0 && h > 0 && bgra.len() == w * h * 4).then(|| Canvas { w, h, first: bgra.clone(), base: bgra.clone(), view: bgra, mask: vec![0; w * h], done: vec![], now: None })
    }
    /// The picture as it is to be seen.
    pub fn view(&self) -> &[u8] {
        &self.view
    }
    pub fn drawn(&self) -> bool {
        !self.done.is_empty()
    }
    /// All that is changed by these returns where.
    pub fn begin(&mut self, tool: Tool, colour: [u8; 3], width: f32, at: (f32, f32)) -> Area {
        self.end();
        let r = width / 2.0 * if tool == Tool::Marker { 4.0 } else { 1.0 };
        self.now = Some((Stroke { tool, colour, r, points: vec![at] }, NOWHERE));
        self.to(at)
    }
    pub fn to(&mut self, at: (f32, f32)) -> Area {
        let Some((mut s, was)) = self.now.take() else { return NOWHERE };
        let (from, last) = (s.points[0], s.points[s.points.len() - 1]);
        let free = matches!(s.tool, Tool::Pen | Tool::Marker);
        if !free {
            s.points.truncate(1);
        }
        s.points.push(at);
        let new = if free {
            self.line(last, at, s.r)
        } else {
            // The whole shape is another one now.
            self.wipe(was);
            match s.tool {
                Tool::Arrow => self.arrow(from, at, s.r),
                Tool::Box => {
                    let c = [from, (at.0, from.1), at, (from.0, at.1)];
                    (0..4).fold(NOWHERE, |a, i| both(a, self.line(c[i], c[(i + 1) % 4], s.r)))
                }
                _ => self.plate(from, at),
            }
        };
        let changed = if free { new } else { both(was, new) };
        self.blend(&s, changed);
        self.now = Some((s, if free { both(was, new) } else { new }));
        changed
    }
    /// The stroke stays.
    pub fn end(&mut self) {
        let Some((s, a)) = self.now.take() else { return };
        for y in a.1..a.3 {
            let row = (y * self.w + a.0) * 4..(y * self.w + a.2.max(a.0)) * 4;
            self.base[row.clone()].copy_from_slice(&self.view[row]);
        }
        self.wipe(a);
        self.done.push(s);
    }
    /// Take back the last one. `false`: there is none.
    pub fn undo(&mut self) -> bool {
        self.end();
        if self.done.pop().is_none() {
            return false;
        }
        self.base.copy_from_slice(&self.first);
        self.view.copy_from_slice(&self.first);
        for s in std::mem::take(&mut self.done) {
            self.now = Some((Stroke { points: vec![s.points[0]], ..s.clone() }, NOWHERE));
            for p in &s.points[1..] {
                self.to(*p);
            }
            self.end();
        }
        true
    }

    fn clip(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Area {
        let at = |v: f32, most: usize| (v.max(0.0) as usize).min(most);
        (at(x0.floor(), self.w), at(y0.floor(), self.h), at(x1.ceil() + 1.0, self.w), at(y1.ceil() + 1.0, self.h))
    }
    fn wipe(&mut self, a: Area) {
        for y in a.1..a.3 {
            self.mask[y * self.w + a.0..y * self.w + a.2.max(a.0)].fill(0);
        }
    }
    /// A line with round ends.
    fn line(&mut self, a: (f32, f32), b: (f32, f32), r: f32) -> Area {
        let out = self.clip(a.0.min(b.0) - r - 1.0, a.1.min(b.1) - r - 1.0, a.0.max(b.0) + r + 1.0, a.1.max(b.1) + r + 1.0);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        for y in out.1..out.3 {
            for x in out.0..out.2 {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / long).clamp(0.0, 1.0);
                let d = (px - t * dx).hypot(py - t * dy);
                let m = &mut self.mask[y * self.w + x];
                *m = (*m).max(((r + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
        out
    }
    fn arrow(&mut self, a: (f32, f32), b: (f32, f32), r: f32) -> Area {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = dx.hypot(dy);
        let head = (r * 9.0).min(long * 0.6) / long.max(1e-3);
        let mut out = self.line(a, b, r);
        for turn in [0.52f32, -0.52] {
            let (s, c) = turn.sin_cos();
            out = both(out, self.line(b, (b.0 - (dx * c - dy * s) * head, b.1 - (dx * s + dy * c) * head), r));
        }
        out
    }
    fn plate(&mut self, a: (f32, f32), b: (f32, f32)) -> Area {
        let out = self.clip(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0) - 1.0, a.1.max(b.1) - 1.0);
        for y in out.1..out.3 {
            self.mask[y * self.w + out.0..y * self.w + out.2.max(out.0)].fill(255);
        }
        out
    }
    /// The mean colour of the square around a place, from the picture below.
    fn square(&self, x: usize, y: usize) -> [u8; 3] {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for y in y..(y + SQUARE).min(self.h) {
            for x in x..(x + SQUARE).min(self.w) {
                (0..3).for_each(|i| sum[i] += u32::from(self.base[(y * self.w + x) * 4 + i]));
                n += 1;
            }
        }
        sum.map(|s| (s / n.max(1)) as u8)
    }
    fn blend(&mut self, s: &Stroke, a: Area) {
        let mut row = vec![[0u8; 3]; self.w.div_ceil(SQUARE)];
        for y in a.1..a.3 {
            if s.tool == Tool::Blur && (y == a.1 || y % SQUARE == 0) {
                for x in a.0 / SQUARE..a.2.div_ceil(SQUARE) {
                    row[x] = self.square(x * SQUARE, y / SQUARE * SQUARE);
                }
            }
            for x in a.0..a.2 {
                let (i, m) = ((y * self.w + x) * 4, u32::from(self.mask[y * self.w + x]));
                for c in 0..3 {
                    let was = u32::from(self.base[i + c]);
                    let to = match s.tool {
                        Tool::Blur => row[x / SQUARE][c].into(),
                        Tool::Marker => was * u32::from(s.colour[c]) / 255,
                        _ => s.colour[c].into(),
                    };
                    self.view[i + c] = ((was * (255 - m) + to * m) / 255) as u8;
                }
            }
        }
    }
}
/// How large the squares are that hide something.
const SQUARE: usize = 12;

#[cfg(test)]
mod tests {
    use super::*;
    fn grey(w: usize, h: usize) -> Canvas {
        Canvas::new(w, h, (0..w * h).flat_map(|i| [(i % 200) as u8, 90, 200, 255]).collect()).unwrap()
    }
    fn at(c: &Canvas, x: usize, y: usize) -> [u8; 3] {
        let i = (y * c.w + x) * 4;
        [c.view[i], c.view[i + 1], c.view[i + 2]]
    }
    #[test]
    fn a_line_is_where_it_was_drawn_and_can_be_taken_back() {
        let mut c = grey(100, 60);
        let before = c.view.clone();
        c.begin(Tool::Pen, [0, 0, 255], 4.0, (10.0, 30.0));
        let changed = c.to((80.0, 30.0));
        assert!(changed.0 <= 8 && changed.2 >= 82 && changed.1 >= 25 && changed.3 <= 35, "{changed:?}");
        assert_eq!(at(&c, 40, 30), [0, 0, 255]);
        assert_eq!(at(&c, 40, 40)[..], before[(40 * 100 + 40) * 4..][..3]);
        c.end();
        assert!(c.drawn() && c.undo() && !c.undo() && !c.drawn());
        assert_eq!(c.view, before);
    }
    #[test]
    fn only_the_last_shape_is_left_of_a_drag() {
        for tool in [Tool::Arrow, Tool::Box, Tool::Blur] {
            let (mut one, mut two) = (grey(120, 90), grey(120, 90));
            one.begin(tool, [9, 9, 9], 4.0, (20.0, 20.0));
            for p in [(110.0, 80.0), (3.0, 5.0), (60.0, 50.0)] {
                one.to(p);
            }
            two.begin(tool, [9, 9, 9], 4.0, (20.0, 20.0));
            two.to((60.0, 50.0));
            assert!(one.view == two.view, "{tool:?}");
        }
    }
    #[test]
    fn undo_keeps_the_strokes_before() {
        let mut c = grey(100, 60);
        c.begin(Tool::Marker, [0, 255, 255], 4.0, (10.0, 10.0));
        c.to((50.0, 14.0));
        c.to((90.0, 10.0));
        c.end();
        let one = c.view.clone();
        c.begin(Tool::Arrow, [0, 0, 0], 4.0, (10.0, 50.0));
        c.to((90.0, 12.0));
        assert!(c.view != one && c.undo());
        assert!(c.view == one);
    }
    #[test]
    fn a_marker_leaves_what_is_dark_dark() {
        let mut c = Canvas::new(40, 40, [[0u8, 0, 0, 255], [255, 255, 255, 255]].concat().repeat(800)).unwrap();
        c.begin(Tool::Marker, [0, 255, 255], 5.0, (0.0, 20.0));
        c.to((40.0, 20.0));
        assert_eq!((at(&c, 20, 20), at(&c, 21, 20)), ([0, 0, 0], [0, 255, 255]));
    }
    #[test]
    fn what_is_blurred_is_one_colour_in_each_square() {
        let mut c = grey(100, 60);
        c.begin(Tool::Blur, [0; 3], 4.0, (0.0, 0.0));
        c.to((48.0, 36.0));
        assert_eq!(at(&c, 1, 1), at(&c, 11, 11));
        assert_ne!(at(&c, 1, 1), at(&c, 13, 1));
    }
    #[test]
    fn outside_of_the_picture_nothing_breaks() {
        let mut c = grey(30, 20);
        for tool in Tool::ALL {
            c.begin(tool, [1, 2, 3], 6.0, (-50.0, -40.0));
            c.to((900.0, 700.0));
            c.to((-900.0, 5.0));
            c.end();
        }
        while c.undo() {}
        assert!(Canvas::new(3, 3, vec![0; 5]).is_none());
    }
}
