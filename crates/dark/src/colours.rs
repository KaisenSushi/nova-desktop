//! The colours of Windows, as the tool asks for them: dark ones instead. Only in this process.
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::ProcessStatus::*;
use windows_sys::Win32::System::SystemServices::*;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::{BOOL, s, w};

const fn grey(n: u32) -> u32 {
    n << 16 | n << 8 | n
}
/// Black, as Nova is. With glass behind the window it is also what lets the glass through: old windows paint without saying
/// how solid a colour is, and then the screen adds it to what is behind.
pub const BACK: u32 = 0;
pub const FIELD: u32 = grey(0x2d);
pub const TEXT: u32 = grey(0xf2);
pub const LINE: u32 = grey(0x40);

/// `None`: as Windows has it, such as the colour of what is selected.
fn dark(index: i32) -> Option<u32> {
    Some(match index {
        0 | 4 | 5 | 12 | 15 | 22 | 30 => BACK,   // scroll bar, menu, window, work space, face, light, menu bar
        6 | 10 | 11 | 16 | 21 => LINE,       // frames and shadows
        20 => grey(0x2c),                    // the light edge
        7 | 8 | 18 | 23 => TEXT,             // menu, window, button, tip
        17 => grey(0x86),                    // what cannot be used
        24 => grey(0x2c),                    // tip
        26 => 0xffb060,                      // links
        29 => grey(0x3a),                    // the line in a menu
        _ => return None,
    })
}
pub fn brush(colour: u32) -> HBRUSH {
    // Black belongs to Windows, and nobody can delete it.
    if colour == 0 {
        return unsafe { GetStockObject(BLACK_BRUSH) } as _;
    }
    static KEPT: OnceLock<std::sync::Mutex<Vec<(u32, usize)>>> = OnceLock::new();
    let mut v = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    // A tool may delete a brush it got from us, as one may with those of Windows, where that does nothing.
    v.retain(|b| b.0 != colour || unsafe { GetObjectType(b.1 as _) } == OBJ_BRUSH as u32);
    if let Some(b) = v.iter().find(|b| b.0 == colour) {
        return b.1 as _;
    }
    let b = unsafe { CreateSolidBrush(colour) };
    v.push((colour, b as usize));
    b
}
/// A brush, which may be only the number of a colour.
pub fn real(b: HBRUSH) -> HBRUSH {
    match b as usize {
        n @ 1..=31 => dark(n as i32 - 1).map_or(b, brush),
        _ => b,
    }
}

unsafe extern "system" fn sys_color(index: i32) -> u32 {
    dark(index).unwrap_or_else(|| unsafe { GetSysColor(index) })
}
unsafe extern "system" fn sys_brush(index: i32) -> HBRUSH {
    dark(index).map_or_else(|| unsafe { GetSysColorBrush(index) }, brush)
}
/// The raised and sunken edges of old: one quiet line.
unsafe extern "system" fn edge(dc: HDC, r: *mut RECT, _: u32, flags: u32) -> i32 {
    unsafe {
        let (mut q, line) = (*r, brush(LINE));
        let mut side = |on: u32, s: RECT| {
            if flags & on != 0 {
                FillRect(dc, &s, line);
            }
        };
        side(BF_LEFT, RECT { right: q.left + 1, ..q });
        side(BF_TOP, RECT { bottom: q.top + 1, ..q });
        side(BF_RIGHT, RECT { left: q.right - 1, ..q });
        side(BF_BOTTOM, RECT { top: q.bottom - 1, ..q });
        let n = |on: u32| if flags & on != 0 { 1 } else { 0 };
        (q.left, q.top, q.right, q.bottom) = (q.left + n(BF_LEFT), q.top + n(BF_TOP), q.right - n(BF_RIGHT), q.bottom - n(BF_BOTTOM));
        if flags & BF_MIDDLE != 0 {
            FillRect(dc, &q, brush(BACK));
        }
        if flags & BF_ADJUST != 0 {
            *r = q;
        }
    }
    1
}
/// A colour of a theme that has no dark look: what is written gets light, what is filled gets dark. One that is so already stays.
fn turned(colour: u32, written: bool) -> u32 {
    let c = [colour & 0xff, colour >> 8 & 0xff, colour >> 16 & 0xff].map(|v| v as f32 / 255.0);
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let light = (hi + lo) / 2.0;
    if (light > 0.6) == written || !written && light <= 0.6 {
        return colour;
    }
    // The same hue at the other end: what is pure white becomes the back of our windows.
    let back = (BACK & 0xff) as f32 / 255.0;
    let to = if written { (1.0 - light * 0.55).max(0.72) } else { back + (1.0 - light) * 0.6 };
    let out = c.map(|v| {
        let part = if light <= 0.0 || light >= 1.0 { 0.0 } else { (v - light) / light.min(1.0 - light) };
        ((to + part * to.min(1.0 - to) * 0.8).clamp(0.0, 1.0) * 255.0).round() as u32
    });
    out[0] | out[1] << 8 | out[2] << 16
}
static THEME_COLOR: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn theme_color(theme: isize, part: i32, state: i32, what: i32, to: *mut u32) -> i32 {
    unsafe {
        let real: unsafe extern "system" fn(isize, i32, i32, i32, *mut u32) -> i32 = std::mem::transmute(THEME_COLOR.load(Relaxed));
        let r = real(theme, part, state, what, to);
        // 3803 is the colour of text; the others are of borders and areas.
        if r == 0 && !to.is_null() {
            *to = turned(*to, what == 3803);
        }
        r
    }
}
static THEME_BACK: AtomicUsize = AtomicUsize::new(0);
/// A theme may paint an area with a picture and say nothing of its colour. So it is painted once where nobody sees it.
unsafe fn light_picture(theme: isize, part: i32, state: i32) -> bool {
    thread_local! { static KNOWN: std::cell::RefCell<Vec<((isize, i32, i32), bool)>> = const { std::cell::RefCell::new(vec![]) }; }
    let key = (theme, part, state);
    if let Some(k) = KNOWN.with_borrow(|v| v.iter().find(|k| k.0 == key).map(|k| k.1)) {
        return k;
    }
    const N: i32 = 24;
    unsafe {
        let mut i: BITMAPINFO = std::mem::zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: N, biHeight: -N, biPlanes: 1, biBitCount: 32, ..i.bmiHeader };
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut light = false;
        if !b.is_null() {
            let was = SelectObject(dc, b as _);
            let r = RECT { left: 0, top: 0, right: N, bottom: N };
            std::mem::transmute::<usize, Paint>(THEME_BACK.load(Relaxed))(theme, dc, part, state, &r, std::ptr::null());
            GdiFlush();
            let all = std::slice::from_raw_parts(bits as *const u32, (N * N) as usize);
            light = all.iter().filter(|c| (0..3).all(|n| **c >> (8 * n) & 0xff > 0xd0)).count() * 10 > all.len() * 8;
            SelectObject(dc, was);
            DeleteObject(b as _);
        }
        DeleteDC(dc);
        KNOWN.with_borrow_mut(|v| {
            if v.len() > 300 {
                v.clear();
            }
            v.push((key, light));
        });
        light
    }
}
/// An area that a theme paints light, and says so: the dark colour for it instead.
unsafe fn area(theme: isize, dc: HDC, part: i32, state: i32, r: *const RECT, clip: *const RECT) -> bool {
    unsafe {
        let real: unsafe extern "system" fn(isize, i32, i32, i32, *mut u32) -> i32 = std::mem::transmute(THEME_COLOR.load(Relaxed));
        let mut c = 0;
        // What it is filled with, or close to for a picture.
        let known = [3821, 3802].iter().any(|what| real(theme, part, state, *what, &mut c) == 0);
        let to = if known { turned(c, false) } else if light_picture(theme, part, state) { BACK } else { c };
        if to == c || r.is_null() {
            return false;
        }
        let mut q = *r;
        if !clip.is_null() {
            let c = *clip;
            q = RECT { left: q.left.max(c.left), top: q.top.max(c.top), right: q.right.min(c.right), bottom: q.bottom.min(c.bottom) };
        }
        FillRect(dc, &q, brush(to));
        true
    }
}
#[repr(C)]
struct Limits {
    size: u32,
    flags: u32,
    clip: RECT,
}
type Paint = unsafe extern "system" fn(isize, HDC, i32, i32, *const RECT, *const Limits) -> i32;
unsafe extern "system" fn theme_back(theme: isize, dc: HDC, part: i32, state: i32, r: *const RECT, how: *const Limits) -> i32 {
    unsafe {
        let clip = if !how.is_null() && (*how).flags & 1 != 0 { &raw const (*how).clip } else { std::ptr::null() };
        if area(theme, dc, part, state, r, clip) {
            return 0;
        }
        std::mem::transmute::<usize, Paint>(THEME_BACK.load(Relaxed))(theme, dc, part, state, r, how)
    }
}
/// The same for those who only say where to stop.
unsafe extern "system" fn theme_back_short(theme: isize, dc: HDC, part: i32, state: i32, r: *const RECT, clip: *const RECT) -> i32 {
    unsafe {
        if clip.is_null() {
            return theme_back(theme, dc, part, state, r, std::ptr::null());
        }
        theme_back(theme, dc, part, state, r, &Limits { size: size_of::<Limits>() as u32, flags: 1, clip: *clip })
    }
}
/// A wide white strip, such as the one behind the title of a page. Pictures and icons are left alone.
unsafe fn strip(dc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, sx: i32, sy: i32, sw: i32, sh: i32) -> bool {
    if w < 200 || sw < 1 || sh < 1 {
        return false;
    }
    unsafe {
        let light = |i: i32, j: i32| {
            let c = GetPixel(from, sx + (sw - 1) * i / 4, sy + (sh - 1) * j / 4);
            c != CLR_INVALID && (0..3).all(|n| c >> (8 * n) & 0xff > 0xe8)
        };
        // The line at its lower edge may be darker.
        if !(0..5).all(|i| (0..4).all(|j| light(i, j))) {
            return false;
        }
        FillRect(dc, &RECT { left: x, top: y, right: x + w, bottom: y + h }, brush(if h < 8 { LINE } else { BACK }));
        true
    }
}
unsafe extern "system" fn stretch(dc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> BOOL {
    unsafe { if rop == SRCCOPY && strip(dc, x, y, w, h, from, sx, sy, sw, sh) { 1 } else { StretchBlt(dc, x, y, w, h, from, sx, sy, sw, sh, rop) } }
}
unsafe extern "system" fn blend(dc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, sx: i32, sy: i32, sw: i32, sh: i32, how: BLENDFUNCTION) -> BOOL {
    unsafe { if strip(dc, x, y, w, h, from, sx, sy, sw, sh) { 1 } else { GdiAlphaBlend(dc, x, y, w, h, from, sx, sy, sw, sh, how) } }
}
/// The light picture behind the pages of a window with tabs.
unsafe extern "system" fn texture(_: HWND, _: u32) -> i32 {
    0
}
unsafe extern "system" fn fill(dc: HDC, r: *const RECT, b: HBRUSH) -> i32 {
    unsafe { FillRect(dc, r, real(b)) }
}

pub unsafe fn start() {
    let ux = LoadLibraryExW(w!("uxtheme.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    // Dark menus: by number, because Windows gives them no names.
    if let Some(f) = GetProcAddress(ux, 135 as _) {
        std::mem::transmute::<_, extern "system" fn(i32) -> i32>(f)(2);
    }
    if let Some(f) = GetProcAddress(ux, 136 as _) {
        std::mem::transmute::<_, extern "system" fn()>(f)();
    }
    modules();
}
/// Parts of the tool that are loaded later need it too.
pub unsafe fn modules() {
    // One at a time: the tool may have windows on several threads, and a page that one makes writable must stay so until it is done.
    static SEEN: std::sync::Mutex<(usize, Option<Instant>)> = std::sync::Mutex::new((0, None));
    let Ok(mut seen) = SEEN.try_lock() else { return };
    let mut all = [std::ptr::null_mut(); 1024];
    let mut n = 0;
    if K32EnumProcessModules(GetCurrentProcess(), all.as_mut_ptr(), size_of_val(&all) as u32, &mut n) == 0 {
        return;
    }
    let host = crate::pages();
    let n = (n as usize / size_of::<HMODULE>()).min(all.len());
    // One may have been in the middle of being loaded: a moment later all are looked at once more.
    let sum = all[..n].iter().fold(n, |s, m| s.rotate_left(5) ^ *m as usize);
    let again = seen.1.is_some_and(|t| t.elapsed() > Duration::from_secs(1));
    if seen.0 == sum && !again {
        return;
    }
    *seen = (sum, (seen.0 != sum).then(Instant::now));
    let user = GetModuleHandleW(w!("user32.dll"));
    let mut me = std::ptr::null_mut();
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, start as *const () as _, &mut me);
    let of = |name| GetProcAddress(user, name).map_or(0, |f| f as usize);
    let ux = GetModuleHandleW(w!("uxtheme.dll"));
    let color = GetProcAddress(ux, s!("GetThemeColor")).map_or(0, |f| f as usize);
    THEME_COLOR.store(color, Relaxed);
    // Some parts of Windows know this one by its number only.
    let back = GetProcAddress(ux, 47 as _).map_or(0, |f| f as usize);
    THEME_BACK.store(back, Relaxed);
    let swaps = [(of(s!("GetSysColor")), sys_color as *const () as usize), (of(s!("GetSysColorBrush")), sys_brush as *const () as usize), (of(s!("FillRect")), fill as *const () as usize), (of(s!("DrawEdge")), edge as *const () as usize),
        (GetProcAddress(ux, s!("EnableThemeDialogTexture")).map_or(0, |f| f as usize), texture as *const () as usize),
        (GetProcAddress(ux, s!("SetWindowTheme")).map_or(0, |f| f as usize), crate::windows::own_theme as *const () as usize)];
    let always = [(Some(c"SetWindowTheme"), 0, crate::windows::own_theme as *const () as usize)];
    let later = [
        (Some(c"GetThemeColor"), 0, theme_color as *const () as usize),
        (Some(c"DrawThemeBackground"), 0, theme_back_short as *const () as usize),
        (None, 47, theme_back as *const () as usize),
    ];
    let gdi = GetModuleHandleW(w!("gdi32.dll"));
    let pictures = |name| GetProcAddress(gdi, name).map_or(0, |f| f as usize);
    let strips = [(pictures(s!("StretchBlt")), stretch as *const () as usize), (pictures(s!("GdiAlphaBlend")), blend as *const () as usize)];
    for m in &all[..n] {
        // It may have gone since it was counted, and may not go while it is looked at.
        let mut held = std::ptr::null_mut();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, *m as _, &mut held) == 0 {
            continue;
        }
        if host && *m == GetModuleHandleW(w!("dui70.dll")) {
            swap(*m as *const u8, &strips);
        }
        if *m != me && *m != user {
            // Who can write the colours of Windows down for good has to see the true ones: the first is what tells them.
            // Brushes and what is painted with them cannot be written down.
            let saves = uses(*m as *const u8, of(s!("SetSysColors")));
            swap(*m as *const u8, &swaps[saves as usize..]);
            if *m != ux {
                swap_later(*m as *const u8, &always);
            }
            // Windows' own themes know their colours. Only the pages of the Control Panel have none that are dark.
            if color != 0 && back != 0 && host && *m != ux {
                swap_later(*m as *const u8, &later);
            }
        }
        FreeLibrary(held);
    }
}
/// Does this part of the tool call that function?
unsafe fn uses(base: *const u8, function: usize) -> bool {
    let mut found = false;
    calls(base, |at| found |= *at == function && function != 0);
    found
}
/// Where a part of the tool keeps the address of a function it calls, put ours.
unsafe fn swap(base: *const u8, swaps: &[(usize, usize)]) {
    calls(base, |at| {
        if let Some((_, new)) = swaps.iter().find(|s| s.0 == *at && s.0 != 0) {
            let mut was = 0;
            if VirtualProtect(at as _, 8, PAGE_READWRITE, &mut was) != 0 {
                *at = *new;
                VirtualProtect(at as _, 8, was, &mut was);
            }
        }
    });
}
/// All places where it keeps such addresses.
unsafe fn calls(base: *const u8, mut each: impl FnMut(*mut usize)) {
    let dos = &*(base as *const IMAGE_DOS_HEADER);
    let nt = &*(base.add(dos.e_lfanew as usize) as *const IMAGE_NT_HEADERS64);
    let table = nt.OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT as usize];
    if dos.e_magic != IMAGE_DOS_SIGNATURE || table.VirtualAddress == 0 {
        return;
    }
    let mut d = base.add(table.VirtualAddress as usize) as *const IMAGE_IMPORT_DESCRIPTOR;
    while (*d).Name != 0 {
        let mut at = base.add((*d).FirstThunk as usize) as *mut usize;
        while *at != 0 {
            each(at);
            at = at.add(1);
        }
        d = d.add(1);
    }
}
/// As the linker writes it. The bindings do not have it.
#[repr(C)]
struct Later {
    _attributes: u32,
    name: u32,
    _module: u32,
    addresses: u32,
    names: u32,
    _rest: [u32; 3],
}
/// The same for functions of the themes that are looked up only when they are needed: by their names or numbers.
unsafe fn swap_later(base: *const u8, swaps: &[(Option<&core::ffi::CStr>, u64, usize)]) {
    let dos = &*(base as *const IMAGE_DOS_HEADER);
    let nt = &*(base.add(dos.e_lfanew as usize) as *const IMAGE_NT_HEADERS64);
    let table = nt.OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT as usize];
    if dos.e_magic != IMAGE_DOS_SIGNATURE || table.VirtualAddress == 0 {
        return;
    }
    let at = |rva: u32| base.add(rva as usize);
    let mut d = at(table.VirtualAddress) as *const Later;
    while (*d).name != 0 {
        let (mut name, mut to) = (at((*d).names) as *const u64, at((*d).addresses) as *mut usize);
        let themes = core::ffi::CStr::from_ptr(at((*d).name) as _).to_bytes().eq_ignore_ascii_case(b"uxtheme.dll");
        while themes && *name != 0 {
            let is = if *name >> 63 == 0 { (Some(core::ffi::CStr::from_ptr(at(*name as u32 + 2) as _)), 0) } else { (None, *name & 0xffff) };
            if let Some((_, _, new)) = swaps.iter().find(|s| (s.0, s.1) == is && s.2 != *to) {
                // Windows may be filling in another one on this page right now. So it stays writable, and is written in a
                // way that says no instead of ending the tool.
                let mut was = 0;
                VirtualProtect(to as _, 8, PAGE_READWRITE, &mut was);
                WriteProcessMemory(GetCurrentProcess(), to as _, new as *const usize as _, 8, std::ptr::null_mut());
            }
            (name, to) = (name.add(1), to.add(1));
        }
        d = d.add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn light(c: u32) -> u32 {
        (c & 0xff) + (c >> 8 & 0xff) + (c >> 16 & 0xff)
    }
    #[test]
    fn written_gets_light_and_filled_gets_dark() {
        assert_eq!(turned(0xffffff, false), BACK);
        assert!(light(turned(0, true)) > 600);
        // The blue title and the green links of the Control Panel keep their hue.
        let (blue, green) = (turned(0x993300, true), turned(0x126e00, true));
        assert!(light(blue) > 450 && blue >> 16 > blue & 0xff, "{blue:06x}");
        assert!(light(green) > 400 && green >> 8 & 0xff > green & 0xff, "{green:06x}");
        // What is dark already is left as it is.
        assert_eq!((turned(0xf0f0f0, true), turned(0x202020, false)), (0xf0f0f0, 0x202020));
    }
}
