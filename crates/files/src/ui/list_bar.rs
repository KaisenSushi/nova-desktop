#![allow(unsafe_op_in_unsafe_fn)]
//! The scrollbar of the file list. That of Windows is opaque and stood beside the glass like a dark strip: it is cut out of
//! the list's window, and the window behind draws a thin one of its own there. Windows still does the scrolling.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use winrust_common::scrollbar::{Bar, Press};

type Cut = (i32, i32, i32); // the list's width and height, and how wide the bar of Windows is
thread_local! {
    static CUT: RefCell<HashMap<isize, Cut>> = RefCell::default();
    static SHOWN: Cell<(i32, i32, i32)> = const { Cell::new((0, 0, 0)) }; // position, end and page as last seen
    static GRAB: Cell<Option<i32>> = const { Cell::new(None) }; // the thumb is held: px below its top
    static HOT: Cell<bool> = const { Cell::new(false) };
}
const KEY: i32 = 4997;

fn list() -> HWND { ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.list)) }

/// The strip in the window's own px, while there is one.
unsafe fn strip(window: HWND) -> Option<RECT> {
    let list = list();
    let bar = CUT.with_borrow(|c| c.get(&(list as isize)).copied()).filter(|c| c.2 > 0)?.2;
    if IsWindowVisible(list) == 0 { return None; }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(list, &mut r);
    MapWindowPoints(ptr::null_mut(), window, &mut r as *mut RECT as *mut POINT, 2);
    Some(rc(r.right - bar, r.top, r.right, r.bottom))
}
unsafe fn state() -> (i32, i32, i32) {
    let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE | SIF_POS, ..std::mem::zeroed() };
    if GetScrollInfo(list(), SB_VERT, &mut i) == 0 { return (0, 0, 0); }
    (i.nPos - i.nMin, (i.nMax - i.nMin + 1 - i.nPage as i32).max(0), i.nPage as i32)
}
fn bar_of(r: &RECT, (_, max, page): (i32, i32, i32)) -> Bar {
    // below the names of the columns
    let head = unsafe {
        let h = SendMessageW(list(), LVM_GETHEADER, 0, 0) as HWND;
        let mut c: RECT = std::mem::zeroed();
        if h.is_null() || IsWindowVisible(h) == 0 { 0 } else { GetClientRect(h, &mut c); c.bottom }
    };
    Bar { top: r.top + head + sc(4), len: r.bottom - r.top - head - sc(8), page, max, min_thumb: sc(36) }
}

/// Before the list paints: whatever changed about its scrolling shows in the bar.
pub(crate) unsafe fn follow(h: HWND) {
    if desk() || !ST.with(|c| c.try_borrow().is_ok_and(|s| s.main_list == h || s.glist == h)) { return; }
    let (mut wr, mut cr): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
    GetWindowRect(h, &mut wr);
    GetClientRect(h, &mut cr);
    let now = (wr.right - wr.left, wr.bottom - wr.top, (wr.right - wr.left - cr.right).max(0));
    let parent = GetParent(h);
    if CUT.with_borrow_mut(|c| c.insert(h as isize, now)) != Some(now) {
        SetWindowRgn(h, CreateRectRgn(0, 0, cr.right, now.1), 1); // it belongs to the window from here on
        dirty(parent);
    }
    let at = state();
    if h == list() && SHOWN.replace(at) != at { dirty(parent); }
}
unsafe fn dirty(window: HWND) { if let Some(r) = strip(window) { InvalidateRect(window, &r, 0); } }

/// In the window's own WM_PAINT: thin at rest, wider while it is pointed at or held.
pub(crate) unsafe fn paint(dc: HDC, window: HWND) {
    let Some(r) = strip(window) else { return };
    fill_rect_solid(dc, &r, listbg());
    let at = state();
    let Some((top, bottom)) = bar_of(&r, at).thumb(at.0) else { return };
    let held = GRAB.get().is_some();
    let lit = hv(KEY, held || HOT.get());
    let w = sc(3) + (sc(4) as f32 * lit).round() as i32;
    let right = r.right - sc(4);
    fill(dc, rc(right - w, top, right, bottom), mix(pal().bg, pal().text, if held { 0.6 } else { 0.3 + 0.15 * lit }), w);
    if lit > 0.0 && lit < 1.0 { winrust_common::frames::next(window, TIMER); }
}
pub(crate) const TIMER: usize = 27;
pub(crate) unsafe fn tick(window: HWND) { KillTimer(window, TIMER); dirty(window); }

unsafe fn go(to: i32) {
    let (list, at) = (list(), state());
    smooth_scroll::cancel(list);
    let unit = if SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize { smooth_scroll::scroll_metrics(list).0 } else { 1 };
    SendMessageW(list, LVM_SCROLL, 0, ((to - at.0) * unit) as isize);
}
/// The mouse on the window behind. True: it was for the bar.
pub(crate) unsafe fn mouse(window: HWND, m: u32, x: i32, y: i32) -> bool {
    let on = strip(window).filter(|r| inside(r, x, y) && state().1 > 0);
    match m {
        WM_LBUTTONDOWN => {
            let Some(r) = on else { return false };
            let at = state();
            match bar_of(&r, at).press(at.0, y) {
                Some(Press::Grab(g)) => { GRAB.set(Some(g)); SetCapture(window); dirty(window); }
                Some(Press::Page(to)) => go(to),
                None => {}
            }
            true
        }
        WM_MOUSEMOVE => {
            if let (Some(g), Some(r)) = (GRAB.get(), strip(window)) { go(bar_of(&r, state()).drag(g, y)); return true; }
            if HOT.replace(on.is_some()) != on.is_some() { dirty(window); }
            if on.is_some() {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            false
        }
        _ => { // let go, lost, or the pointer has left
            let held = GRAB.take().is_some();
            if m == WM_LBUTTONUP && held { ReleaseCapture(); }
            if m != WM_LBUTTONUP { HOT.set(false); }
            dirty(window);
            held
        }
    }
}
