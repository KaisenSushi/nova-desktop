//! The colours of Windows, as the tool asks for them: dark ones instead. Only in this process.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::ProcessStatus::*;
use windows_sys::Win32::System::SystemServices::*;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::{s, w};

const fn grey(n: u32) -> u32 {
    n << 16 | n << 8 | n
}
pub const BACK: u32 = grey(0x1c);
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
    static KEPT: OnceLock<std::sync::Mutex<Vec<(u32, usize)>>> = OnceLock::new();
    let mut v = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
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
    static SEEN: AtomicUsize = AtomicUsize::new(0);
    let mut all = [std::ptr::null_mut(); 1024];
    let mut n = 0;
    if K32EnumProcessModules(GetCurrentProcess(), all.as_mut_ptr(), size_of_val(&all) as u32, &mut n) == 0 {
        return;
    }
    let n = (n as usize / size_of::<HMODULE>()).min(all.len());
    if SEEN.swap(n, Relaxed) == n {
        return;
    }
    let user = GetModuleHandleW(w!("user32.dll"));
    let mut me = std::ptr::null_mut();
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, start as *const () as _, &mut me);
    let of = |name| GetProcAddress(user, name).map_or(0, |f| f as usize);
    let swaps = [(of(s!("GetSysColor")), sys_color as *const () as usize), (of(s!("GetSysColorBrush")), sys_brush as *const () as usize), (of(s!("FillRect")), fill as *const () as usize), (of(s!("DrawEdge")), edge as *const () as usize),
        (GetProcAddress(GetModuleHandleW(w!("uxtheme.dll")), s!("EnableThemeDialogTexture")).map_or(0, |f| f as usize), texture as *const () as usize)];
    for m in &all[..n] {
        if *m != me && *m != user {
            swap(*m as *const u8, &swaps);
        }
    }
}
/// Where a part of the tool keeps the address of a function it calls, put ours.
unsafe fn swap(base: *const u8, swaps: &[(usize, usize)]) {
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
            if let Some((_, new)) = swaps.iter().find(|s| s.0 == *at && s.0 != 0) {
                let mut was = 0;
                if VirtualProtect(at as _, 8, PAGE_READWRITE, &mut was) != 0 {
                    *at = *new;
                    VirtualProtect(at as _, 8, was, &mut was);
                }
            }
            at = at.add(1);
        }
        d = d.add(1);
    }
}
