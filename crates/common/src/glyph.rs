//! An icon of the icon font exactly in the middle of its button. GDI puts a letter on whole pixels and counts its empty
//! margins in, so an icon stood up to a pixel beside the middle of its highlight; here its shape itself is centred.
use std::{cell::RefCell, collections::HashMap, ptr, sync::LazyLock};
use windows_sys::Win32::{
    Foundation::{COLORREF, POINT, RECT},
    Graphics::{
        Gdi::{BeginPath, CreateCompatibleDC, CreateFontIndirectW, DeleteDC, DeleteObject, EndPath, GetCurrentObject, GetObjectW, GetPath, HDC, LOGFONTW, OBJ_FONT, SelectObject, SetBkMode, TRANSPARENT, TextOutW},
        GdiPlus::*,
    },
};

static READY: LazyLock<bool> = LazyLock::new(|| unsafe {
    let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
    input.GdiplusVersion = 1;
    GdiplusStartup(&mut token, &input, ptr::null_mut()) == 0
});

/// The shape with its middle at 0, 0, and whether its lines are sharp in a button that is an odd number of pixels wide
/// and high, or an even one: a line one pixel wide has no middle in an even one. It is kept for as long as the thread is there.
struct Shape {
    path: *mut GpPath,
    /// Of Nova's own icons: the lines with their width, and what has the highlight colour.
    own: Option<(*mut GpPath, f32, *mut GpPath)>,
    odd: (bool, bool),
}

/// How sharp the shape is with its middle at these parts of a pixel: full pixels count for more than two half ones.
unsafe fn sharpness(shape: &Shape, size: i32, x: f32, y: f32) -> f32 {
    const PARGB32: i32 = 0x000E_200B;
    let side = 2 * size + 4;
    let mut px = vec![0u32; (side * side) as usize];
    unsafe {
        let (mut bmp, mut g, mut b) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        GdipCreateBitmapFromScan0(side, side, side * 4, PARGB32, px.as_mut_ptr().cast(), &mut bmp);
        GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
        GdipCreateSolidFill(0xFFFF_FFFF, &mut b);
        fill(g, shape, 0xFFFF_FFFF, b, b, (side / 2) as f32 + x, (side / 2) as f32 + y);
        GdipDeleteBrush(b as *mut GpBrush);
        GdipDeleteGraphics(g);
        GdipDisposeImage(bmp as *mut GpImage);
    }
    px.iter().map(|p| ((p >> 24) as f32 / 255.0).powi(2)).sum()
}

unsafe fn fill(g: *mut GpGraphics, shape: &Shape, argb: u32, b: *mut GpSolidFill, hi: *mut GpSolidFill, x: f32, y: f32) {
    unsafe {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        GdipTranslateWorldTransform(g, x, y, MatrixOrderPrepend);
        if let Some((_, _, accent)) = shape.own {
            GdipFillPath(g, hi as *mut GpBrush, accent);
        }
        GdipFillPath(g, b as *mut GpBrush, shape.path);
        if let Some((lines, width, _)) = shape.own {
            let mut pen = ptr::null_mut();
            GdipCreatePen1(argb, width, UnitPixel, &mut pen);
            GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(g, pen, lines);
            GdipDeletePen(pen);
        }
    }
}

thread_local!(static SHAPES: RefCell<HashMap<(u16, i32), Option<Shape>>> = RefCell::default());

/// Whether `s` is one icon and nothing else.
pub fn is_icon(s: &str) -> bool {
    let mut c = s.chars();
    matches!((c.next(), c.next()), (Some('\u{E700}'..='\u{F8FF}'), None))
}

/// The outline as GDI has it. GDI+ would read all fonts of the PC for its first letter, and the window waited for that.
unsafe fn outline(f: &LOGFONTW, c: u16, size: i32) -> Option<*mut GpPath> {
    const FINE: i32 = 64; // GDI counts in whole pixels
    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        let font = CreateFontIndirectW(&LOGFONTW { lfHeight: -size * FINE, lfWidth: 0, ..*f });
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32); // or the path is that of its box
        BeginPath(dc);
        TextOutW(dc, 0, 0, &c, 1);
        EndPath(dc);
        let n = GetPath(dc, ptr::null_mut(), ptr::null_mut(), 0).max(0) as usize;
        let (mut at, mut kinds) = (vec![POINT::default(); n], vec![0u8; n]);
        let n = GetPath(dc, at.as_mut_ptr(), kinds.as_mut_ptr(), n as i32);
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteDC(dc);
        if n <= 0 {
            return None;
        }
        let at: Vec<PointF> = at.iter().map(|p| PointF { X: p.x as f32 / FINE as f32, Y: p.y as f32 / FINE as f32 }).collect();
        // PT_MOVETO 6, PT_LINETO 2, PT_BEZIERTO 4, and 1 for the end of a figure
        let kinds: Vec<u8> = kinds.iter().map(|k| match k & 6 { 6 => 0, 4 => 3, _ => 1 } | if k & 1 != 0 { 0x80 } else { 0 }).collect();
        let mut path = ptr::null_mut();
        (GdipCreatePath2(at.as_ptr(), kinds.as_ptr(), n, FillModeWinding, &mut path) == 0).then_some(path)
    }
}

/// One of Nova's own icons at this size, its middle at 0, 0.
unsafe fn sign(c: u16, size: i32) -> Option<Shape> {
    use smooth_shapes::icons::{self, Figure, GRID, Seg};
    let icon = icons::icon(char::from_u32(c.into())?)?;
    let k = size as f32 / GRID;
    let width = icons::weight(size as f32);
    let (cx, cy) = icon.ink(width).center_point();
    let at = |p: icons::Point| ((p.0 - cx) * k, (p.1 - cy) * k);
    let build = |figures: &[Figure]| unsafe {
        let mut path = ptr::null_mut();
        GdipCreatePath(FillModeWinding, &mut path);
        for f in figures {
            GdipStartPathFigure(path);
            let mut a = at(f.from);
            for s in &f.segs {
                a = match *s {
                    Seg::Line(p) => { let p = at(p); GdipAddPathLine(path, a.0, a.1, p.0, p.1); p }
                    Seg::Curve(b, c, p) => { let (b, c, p) = (at(b), at(c), at(p)); GdipAddPathBezier(path, a.0, a.1, b.0, b.1, c.0, c.1, p.0, p.1); p }
                };
            }
            if f.closed { GdipClosePathFigure(path); }
        }
        path
    };
    Some(Shape { path: build(&icon.solid), own: Some((build(&icon.lines), width * k, build(&icon.accent))), odd: (false, false) })
}

unsafe fn shape(f: &LOGFONTW, c: u16, size: i32) -> Option<Shape> {
    unsafe {
        if let Some(mut own) = sign(c, size) {
            own.odd = own.sharpest(size);
            return Some(own);
        }
        let path = outline(f, c, size)?;
        let mut b = RectF { X: 0.0, Y: 0.0, Width: 0.0, Height: 0.0 };
        // first into straight pieces: the points that only pull at a curve lie outside of it
        if GdipFlattenPath(path, ptr::null_mut(), 0.05) != 0 || GdipGetPathWorldBounds(path, &mut b, ptr::null(), ptr::null()) != 0 || b.Width <= 0.0 {
            GdipDeletePath(path);
            return None;
        }
        let mut to = ptr::null_mut();
        GdipCreateMatrix2(1.0, 0.0, 0.0, 1.0, -(b.X + b.Width / 2.0), -(b.Y + b.Height / 2.0), &mut to);
        GdipTransformPath(path, to);
        GdipDeleteMatrix(to);
        let mut s = Shape { path, own: None, odd: (false, false) };
        s.odd = s.sharpest(size);
        Some(s)
    }
}

/// `r` for the icon `s` and its highlight: up to a pixel narrower and lower, so that the icon has an exact middle there
/// and sharp lines too.
///
/// # Safety
/// `dc` must be a device context with the icon font selected.
pub unsafe fn fit(dc: HDC, s: &str, r: RECT) -> RECT {
    unsafe { with(dc, s, |shape| shape.fit(r)) }.unwrap_or(r)
}

impl Shape {
    fn sharpest(&self, size: i32) -> (bool, bool) {
        let mut best = (unsafe { sharpness(self, size, 0.0, 0.0) } * 1.03, (false, false));
        for odd in [(true, true), (true, false), (false, true)] {
            let s = unsafe { sharpness(self, size, if odd.0 { 0.5 } else { 0.0 }, if odd.1 { 0.5 } else { 0.0 }) };
            if s > best.0 {
                best = (s, odd);
            }
        }
        best.1
    }
    fn fit(&self, r: RECT) -> RECT {
        let less = |long: i32, odd: bool| (long > 1 && (long % 2 != 0) != odd) as i32;
        RECT { right: r.right - less(r.right - r.left, self.odd.0), bottom: r.bottom - less(r.bottom - r.top, self.odd.1), ..r }
    }
}

/// Draws the icon `s` in the middle of `r` (as `fit` makes it), in the font that is selected in `dc`. False: it is not
/// one, or cannot be drawn so.
///
/// # Safety
/// `dc` must be a device context.
pub unsafe fn centred(dc: HDC, s: &str, r: RECT, c: COLORREF) -> bool {
    unsafe {
        with(dc, s, |shape| {
            let r = shape.fit(r);
            let mut g = ptr::null_mut();
            if GdipCreateFromHDC(dc, &mut g) != 0 {
                return false;
            }
            let (mut b, mut hi, pal) = (ptr::null_mut(), ptr::null_mut(), crate::style::pal());
            GdipCreateSolidFill(argb(c), &mut b);
            GdipCreateSolidFill(argb(if c == pal.text { pal.accent } else { c }), &mut hi);
            fill(g, shape, argb(c), b, hi, (r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
            GdipDeleteBrush(b as *mut GpBrush);
            GdipDeleteBrush(hi as *mut GpBrush);
            GdipDeleteGraphics(g);
            true
        })
    }
    .unwrap_or(false)
}

/// One of Nova's own icons at a size and with its middle at a point. False: there is none for this sign.
///
/// # Safety
/// `dc` must be a device context.
pub unsafe fn sign_on(dc: HDC, c: char, size: i32, at: (f32, f32), ink: COLORREF, accent: COLORREF) -> bool {
    unsafe {
        let mut g = ptr::null_mut();
        if !*READY || GdipCreateFromHDC(dc, &mut g) != 0 {
            return false;
        }
        let done = paint(g, c, size, at, ink, accent);
        GdipDeleteGraphics(g);
        done
    }
}

/// The same as premultiplied pixels, `size` by `size`.
pub fn sign_pixels(c: char, size: i32, ink: COLORREF, accent: COLORREF) -> Option<Box<[u32]>> {
    const PARGB32: i32 = 0x000E_200B;
    let mut px = vec![0u32; (size * size) as usize].into_boxed_slice();
    unsafe {
        let (mut bmp, mut g) = (ptr::null_mut(), ptr::null_mut());
        if !*READY || GdipCreateBitmapFromScan0(size, size, size * 4, PARGB32, px.as_mut_ptr().cast(), &mut bmp) != 0 {
            return None;
        }
        GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
        let done = paint(g, c, size, (size as f32 / 2.0, size as f32 / 2.0), ink, accent);
        GdipDeleteGraphics(g);
        GdipDisposeImage(bmp as *mut GpImage);
        done.then_some(px)
    }
}

fn argb(c: COLORREF) -> u32 {
    0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
}

unsafe fn paint(g: *mut GpGraphics, c: char, size: i32, at: (f32, f32), ink: COLORREF, accent: COLORREF) -> bool {
    let Some(c) = u16::try_from(c as u32).ok() else { return false };
    SHAPES.with_borrow_mut(|all| unsafe {
        // under a size of its own: letters of the font are kept in the same list
        let Some(shape) = all.entry((c, -size)).or_insert_with(|| sign(c, size)) else { return false };
        let (mut b, mut hi) = (ptr::null_mut(), ptr::null_mut());
        GdipCreateSolidFill(argb(ink), &mut b);
        GdipCreateSolidFill(argb(accent), &mut hi);
        fill(g, shape, argb(ink), b, hi, at.0, at.1);
        GdipDeleteBrush(b as *mut GpBrush);
        GdipDeleteBrush(hi as *mut GpBrush);
        true
    })
}

unsafe fn with<T>(dc: HDC, s: &str, then: impl FnOnce(&Shape) -> T) -> Option<T> {
    if !is_icon(s) || !*READY {
        return None;
    }
    let c16 = s.chars().next().unwrap_or_default() as u16;
    unsafe {
        let mut f: LOGFONTW = std::mem::zeroed();
        if GetObjectW(GetCurrentObject(dc, OBJ_FONT as _), size_of::<LOGFONTW>() as i32, &mut f as *mut _ as *mut _) == 0 || f.lfHeight >= 0 {
            return None;
        }
        SHAPES.with_borrow_mut(|all| {
            all.entry((c16, -f.lfHeight)).or_insert_with(|| shape(&f, c16, -f.lfHeight)).as_ref().map(then)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    /// As much light left of the middle as right of it, and above as below, in even and in odd buttons.
    #[test]
    fn a_round_icon_is_in_the_middle() {
        assert!(is_icon("\u{E946}") && !is_icon("i") && !is_icon("\u{E946}\u{E946}") && !is_icon(""));
        unsafe {
            for (side, size) in [(36, 16), (35, 16), (45, 20), (54, 24)] {
                let dc = CreateCompatibleDC(ptr::null_mut());
                let mut bi: BITMAPINFO = std::mem::zeroed();
                bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                let mut bits = ptr::null_mut();
                let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
                let old = SelectObject(dc, bmp);
                let face: Vec<u16> = crate::style::icon_face().encode_utf16().chain([0]).collect();
                let f = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
                let of = SelectObject(dc, f);
                let all = RECT { left: 0, top: 0, right: side, bottom: side };
                let r = fit(dc, "\u{E946}", all);
                assert!(side - r.right <= 1 && side - r.bottom <= 1);
                assert!(centred(dc, "\u{E946}", all, 0xFFFFFF));
                GdiFlush();
                let px = std::slice::from_raw_parts(bits as *const u32, (side * side) as usize);
                let (mut sum, mut x, mut y) = (0.0, 0.0, 0.0);
                for (i, p) in px.iter().enumerate() {
                    let v = (p & 0xFF) as f32;
                    (sum, x, y) = (sum + v, x + v * ((i as i32 % side) as f32 + 0.5), y + v * ((i as i32 / side) as f32 + 0.5));
                }
                let (mx, my) = (r.right as f32 / 2.0, r.bottom as f32 / 2.0);
                assert!(sum > 0.0 && (x / sum - mx).abs() < 0.1 && (y / sum - my).abs() < 0.2, "{side} {size}: {} {}", x / sum - mx, y / sum - my);
                SelectObject(dc, of);
                SelectObject(dc, old);
                DeleteObject(f);
                DeleteObject(bmp);
                DeleteDC(dc);
            }
        }
    }
}
