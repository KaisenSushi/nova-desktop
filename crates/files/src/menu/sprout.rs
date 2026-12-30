//! A menu opens out of a drop at the pointer. It is a window of Windows, so what grows is the part of it that is left: all rows are
//! drawn first, out of sight, and then uncovered. Only its size springs; it cannot swing further than it is large.
use super::*;
use smooth_motion::Spring;
use std::sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}};
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmFlush, DwmSetWindowAttribute};

const SPRING: Spring = Spring::new(26.0, 0.8);
/// It is done by then, whatever happened to its messages.
const LAST: Duration = Duration::from_millis(600);
/// To the window behind the menu: the rows can be drawn, and the next frame has come.
pub(super) const BEGIN: u32 = WM_APP;
pub(super) const STEP: u32 = WM_APP + 1;

struct Growing { menu: HWND, win: HWND, size: (i32, i32), at: (f32, f32), since: Instant, begun: bool, seen: Arc<AtomicBool> }
thread_local! { static ALL: RefCell<Vec<Growing>> = const { RefCell::new(Vec::new()) }; }

/// How the other menus come has no place beside this.
pub(crate) fn no_other() -> u32 { if winrust_common::motion::enabled() { TPM_NOANIMATION } else { 0 } }

/// What is seen of a `w` by `h` box when it has grown by `part` (0 to 1) from a drop as wide as `drop`: left, top, right, bottom.
/// `at` is the point it grows from, as parts of the box, and stays where it is.
fn grown((w, h): (i32, i32), drop: i32, at: (f32, f32), part: f32) -> [i32; 4] {
    let along = |all: i32, at: f32| {
        let small = drop.min(all) as f32;
        let size = small + (all as f32 - small) * part;
        let from = ((all as f32 - size) * at).round();
        (from as i32, (from + size).round().min(all as f32) as i32)
    };
    let ((l, r), (t, b)) = (along(w, at.0), along(h, at.1));
    [l, t, r, b]
}

unsafe fn cloak(menu: HWND, on: bool) {
    let on = on as i32;
    DwmSetWindowAttribute(menu, DWMWA_CLOAK as u32, (&raw const on).cast(), 4);
}

/// The menu has come up, and `win` is the window behind it. Its region is that of the whole menu already.
pub(super) unsafe fn begin(menu: HWND, win: HWND, size: (i32, i32)) {
    if !winrust_common::motion::enabled() { return; }
    cloak(menu, true);
    ALL.with_borrow_mut(|v| v.push(Growing { menu, win, size, at: (0.0, 0.0), since: Instant::now(), begun: false, seen: Arc::new(AtomicBool::new(true)) }));
    if PostMessageW(win, BEGIN, 0, 0) == 0 { end(win); }
}

/// Where the pointer is on the menu, or next to it, as parts of its size.
unsafe fn from(menu: HWND, size: (i32, i32)) -> (f32, f32) {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    if GetWindowRect(menu, &mut r) == 0 || GetCursorPos(&mut p) == 0 { return (0.0, 0.0); }
    let part = |v: i32, from: i32, all: i32| ((v - from) as f32 / all.max(1) as f32).clamp(0.0, 1.0);
    (part(p.x, r.left, size.0), part(p.y, r.top, size.1))
}

/// Is the menu before `win` still growing?
pub(super) fn growing(win: HWND) -> bool { ALL.with_borrow(|v| v.iter().any(|g| g.win == win)) }

pub(super) unsafe fn message(win: HWND, m: u32) {
    let Some((menu, size, at, since, begun, seen)) = ALL.with_borrow(|v| v.iter().find(|g| g.win == win).map(|g| (g.menu, g.size, g.at, g.since, g.begun, g.seen.clone()))) else { return };
    seen.store(true, SeqCst);
    if since.elapsed() > LAST { return end(win); }
    if m == BEGIN {
        // A submenu has its place only now. Windows copies its rows to it bit by bit, and only where it is seen: without drawing all of
        // it here, what is uncovered after that stays white.
        let at = from(menu, size);
        RedrawWindow(menu, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        if !growing(win) { return; }
        show(menu, size, at, 0.0);
        cloak(menu, false);
        ALL.with_borrow_mut(|v| if let Some(g) = v.iter_mut().find(|g| g.win == win) { (g.at, g.since, g.begun) = (at, Instant::now(), true) });
        // With the screen, which is faster than any timer. The menu has the thread for itself, and only one message waits at a time.
        let to = win as usize;
        let _ = std::thread::Builder::new().name("menu-grow".into()).spawn(move || {
            let since = Instant::now();
            while since.elapsed() < LAST {
                let frame = Instant::now();
                if DwmFlush() < 0 || frame.elapsed().as_millis() < 1 { std::thread::sleep(Duration::from_millis(5)); }
                if seen.swap(false, SeqCst) && PostMessageW(to as HWND, STEP, 0, 0) == 0 { return; }
            }
        });
        return;
    }
    if !begun { return; }
    let part = SPRING.sample(0.0, 0.0, 1.0, since.elapsed().as_secs_f32()).0;
    if part >= 0.998 || ahead(menu, size, at, part) { end(win) } else { show(menu, size, at, part) }
}

fn seen((w, h): (i32, i32), at: (f32, f32), part: f32) -> [i32; 4] {
    let inset = chrome::frame_inset();
    grown((w - 2 * inset, h - 2 * inset), (2 * chrome::radius()).max(sc(12)), at, part)
}

/// Is the pointer on a row that is still to come? A click there would go to what is below.
unsafe fn ahead(menu: HWND, size: (i32, i32), at: (f32, f32), part: f32) -> bool {
    let (mut r, mut p, inset) = (RECT::default(), POINT::default(), chrome::frame_inset());
    if GetWindowRect(menu, &mut r) == 0 || GetCursorPos(&mut p) == 0 { return false; }
    beyond((p.x - r.left - inset, p.y - r.top - inset), (size.0 - 2 * inset, size.1 - 2 * inset), seen(size, at, part), sc(4))
}
/// Inside the box, but more than `near` outside of the part of it that is seen.
fn beyond((x, y): (i32, i32), (w, h): (i32, i32), [l, t, r, b]: [i32; 4], near: i32) -> bool {
    (0..w).contains(&x) && (0..h).contains(&y) && !((l - near..r + near).contains(&x) && (t - near..b + near).contains(&y))
}

unsafe fn show(menu: HWND, size: (i32, i32), at: (f32, f32), part: f32) {
    let (inset, r) = (chrome::frame_inset(), chrome::radius());
    let [left, top, right, bottom] = seen(size, at, part);
    let one = (r > 0) as i32; // a round region leaves out its last column and row
    // Without drawing anything again: it is all there.
    SetWindowRgn(menu, CreateRoundRectRgn(inset + left, inset + top, inset + right + one, inset + bottom + one, 2 * r, 2 * r), FALSE);
}

/// All of the menu is there, also when it was closed on the way: Windows keeps its window for the next one.
pub(super) unsafe fn end(win: HWND) {
    let Some(g) = ALL.with_borrow_mut(|v| v.iter().position(|g| g.win == win).map(|i| v.swap_remove(i))) else { return };
    chrome::trim(g.menu, g.size.0, g.size.1);
    RedrawWindow(g.menu, ptr::null(), ptr::null_mut(), RDW_INVALIDATE); // a row picked out on the way was drawn only as far as it was seen
    cloak(g.menu, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_from_the_pointer_to_the_whole_menu() {
        let size = (240, 400);
        for at in [(0.0, 0.0), (1.0, 1.0), (0.3, 0.0), (0.5, 1.0)] {
            assert_eq!(grown(size, 22, at, 1.0), [0, 0, 240, 400]);
            let [l, t, r, b] = grown(size, 22, at, 0.0);
            assert_eq!((r - l, b - t), (22, 22));
            let (x, y) = (at.0 * 240.0, at.1 * 400.0);
            assert!(l as f32 <= x + 1.0 && r as f32 >= x - 1.0 && t as f32 <= y + 1.0 && b as f32 >= y - 1.0, "the pointer is on it: {at:?}");
            let mut last = [l, t, r, b];
            for i in 1..=20 {
                let now = grown(size, 22, at, i as f32 / 20.0);
                assert!(now[0] <= last[0] && now[1] <= last[1] && now[2] >= last[2] && now[3] >= last[3] && now[2] <= 240 && now[3] <= 400);
                last = now;
            }
        }
        assert_eq!(grown((240, 10), 22, (0.0, 0.0), 0.0), [0, 0, 22, 10], "lower than the drop");
    }

    #[test]
    fn whoever_is_faster_gets_all_of_it() {
        let seen = [0, 0, 60, 80];
        assert!(beyond((30, 200), (240, 400), seen, 4) && beyond((70, 20), (240, 400), seen, 4));
        assert!(!beyond((30, 40), (240, 400), seen, 4) && !beyond((62, 82), (240, 400), seen, 4), "on it, or as good as");
        assert!(!beyond((-2, -2), (240, 400), seen, 4) && !beyond((300, 20), (240, 400), seen, 4), "not on the menu at all");
    }

    #[test]
    fn it_is_there_soon() {
        assert!(SPRING.sample(0.0, 0.0, 1.0, 0.1).0 > 0.75);
        assert!((1..200).any(|ms| SPRING.sample(0.0, 0.0, 1.0, ms as f32 / 1000.0).0 >= 0.998));
    }
}
