//! An offscreen picture a paint draws into, kept from one paint to the next: making one the size of a window for every
//! frame of a hover, a drag or a pan costs more than most of what is drawn into it.
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, SRCCOPY, SelectObject};

/// How much of what is behind the window its glass covers with black, 0 to 255. GDI knows nothing of that: it leaves every
/// pixel it touches as clear as can be, so it is put in on the way to the window.
static VEIL: AtomicU32 = AtomicU32::new(0);
const LIGHT: u32 = 256;
/// `light`: the windows are not black, so what is painted has to give way to let something through.
pub fn set_veil(much: u8, light: bool) { VEIL.store(if much > 0 && light { u32::from(much) | LIGHT } else { much.into() }, Relaxed); }
/// What `veil` said before.
pub fn restore_veil(was: u32) { VEIL.store(was, Relaxed); }
/// Glass of another colour than black?
pub fn light() -> bool { veil() & LIGHT != 0 }
/// 0: no glass.
pub fn veil() -> u32 { VEIL.load(Relaxed) }

/// Pixels as GDI has painted them, for a window of glass. On black: as opaque as the veil, and more where they are brighter
/// than that. On light: all of them as opaque as the veil.
pub fn veiled(px: &mut [u32], veil: u32) {
    let much = veil & 255;
    if veil == 0 { return; }
    // most of a window is its background, and this runs in every frame of a slide
    if veil & LIGHT == 0 {
        for p in px {
            let c = *p & 0x00FF_FFFF;
            *p = if c == 0 { much << 24 } else { c | much.max(c & 255).max(c >> 8 & 255).max(c >> 16) << 24 };
        }
        return;
    }
    let (white, k) = (much * 0x0101_0101, much + 1);
    for p in px {
        // read back from the window: it has been here
        if *p >> 24 == much { continue; }
        let c = *p & 0x00FF_FFFF;
        *p = if c == 0x00FF_FFFF { white } else { ((c & 0x00FF_00FF) * k >> 8 & 0x00FF_00FF) | ((c & 0xFF00) * k >> 8 & 0xFF00) | much << 24 };
    }
}

/// Copies a finished picture that is no `BackBuffer` into the window.
///
/// # Safety
/// Both are valid DCs, `wdc` that of the window painted.
#[allow(clippy::too_many_arguments)]
pub unsafe fn put(wdc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, fx: i32, fy: i32) {
    if w <= 0 || h <= 0 { return; }
    thread_local!(static ROOM: BackBuffer = const { BackBuffer::new() });
    unsafe {
        if veil() == 0 { BitBlt(wdc, x, y, w, h, from, fx, fy, SRCCOPY); return; }
        ROOM.with(|b| {
            let dc = b.get(wdc, w, h);
            if dc.is_null() { return; }
            BitBlt(dc, 0, 0, w, h, from, fx, fy, SRCCOPY);
            b.show_at(wdc, x, y, &RECT { left: 0, top: 0, right: w, bottom: h });
        });
    }
}

/// One per paint function, in a `thread_local`. Its picture is at least as big as asked and holds the last paint:
/// the caller draws over all of its part.
pub struct BackBuffer(Cell<(HDC, HBITMAP, i32, i32)>, Cell<*mut u32>);

impl Default for BackBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl BackBuffer {
    pub const fn new() -> Self {
        Self(Cell::new((null_mut(), null_mut(), 0, 0)), Cell::new(null_mut()))
    }

    /// A DC with a picture of at least `w` x `h` selected; null when Windows has no memory for it.
    ///
    /// # Safety
    /// `wdc` is a valid DC of the window painted.
    pub unsafe fn get(&self, wdc: HDC, w: i32, h: i32) -> HDC {
        let (mut dc, old, ow, oh) = self.0.get();
        if !old.is_null() && w <= ow && h <= oh {
            return dc;
        }
        let (w, h) = (w.max(ow).max(1), h.max(oh).max(1)); // only grows: a pane dragged wider and narrower keeps one
        unsafe {
            if dc.is_null() {
                dc = CreateCompatibleDC(wdc);
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bmp = if dc.is_null() { null_mut() } else { CreateDIBSection(wdc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
            if bmp.is_null() {
                self.0.set((dc, old, ow, oh));
                return null_mut();
            }
            SelectObject(dc, bmp);
            if !old.is_null() {
                DeleteObject(old);
            }
            self.0.set((dc, bmp, w, h));
            self.1.set(bits.cast());
        }
        dc
    }

    /// Copies the finished picture into the window.
    ///
    /// # Safety
    /// `wdc` is a valid DC of the window painted.
    pub unsafe fn show(&self, wdc: HDC, r: &RECT) {
        unsafe { self.show_at(wdc, r.left, r.top, r) };
    }
    /// The part `r` of it, with its corner at (`x`, `y`).
    ///
    /// # Safety
    /// As for `show`.
    pub unsafe fn show_at(&self, wdc: HDC, x: i32, y: i32, r: &RECT) {
        let (dc, _, w, h) = self.0.get();
        let (right, bottom) = (r.right.min(w), r.bottom.min(h));
        if dc.is_null() || right <= r.left || bottom <= r.top { return; }
        unsafe {
            if veil() > 0 {
                GdiFlush();
                for row in r.top..bottom {
                    let line = self.1.get().add((row * w + r.left) as usize);
                    veiled(std::slice::from_raw_parts_mut(line, (right - r.left) as usize), veil());
                }
            }
            BitBlt(wdc, x, y, right - r.left, bottom - r.top, dc, r.left, r.top, SRCCOPY);
        }
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        let (dc, bmp, ..) = self.0.get();
        unsafe {
            if !dc.is_null() {
                DeleteDC(dc); // first: a bitmap still selected is not deleted
            }
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC, SetPixel};

    #[test]
    fn a_veil_covers_what_is_behind_but_not_what_is_painted() {
        let mut px = [0x0000_0000, 0x00FF_FFFF, 0xFF10_2030, 0x0000_FA00];
        veiled(&mut px, 230);
        assert_eq!(px, [0xE600_0000, 0xFFFF_FFFF, 0xE610_2030, 0xFA00_FA00]);
        let same = px;
        veiled(&mut px, 230);
        assert_eq!(px, same, "twice is as good as once");
        veiled(&mut px, 0);
        assert_eq!(px, same);
        let mut px = [0x00FF_FFFF, 0xFF00_0000, 0x0080_8080];
        veiled(&mut px, 230 | LIGHT);
        assert_eq!(px, [0xE6E6_E6E6, 0xE600_0000, 0xE673_7373]);
        let same = px;
        veiled(&mut px, 230 | LIGHT);
        assert_eq!(px, same, "twice is as good as once");
    }
    #[test]
    fn is_kept_and_only_grows() {
        unsafe {
            let screen = GetDC(null_mut());
            let b = BackBuffer::new();
            let dc = b.get(screen, 40, 20);
            assert!(!dc.is_null());
            let first = b.0.get().1;
            assert_eq!((b.get(screen, 30, 10), b.0.get().1), (dc, first), "a smaller window draws into the same one");
            assert_eq!(b.get(screen, 30, 50), dc);
            assert_eq!((b.0.get().2, b.0.get().3), (40, 50));
            SetPixel(dc, 39, 49, 0x0000_00FF);
            assert_eq!(GetPixel(dc, 39, 49), 0x0000_00FF, "the bigger picture is the one selected");
            ReleaseDC(null_mut(), screen);
        }
    }
}
