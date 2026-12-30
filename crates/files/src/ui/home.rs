#![allow(unsafe_op_in_unsafe_fn)]
//! The page a window begins with: the folders of Quick access and the drives as tiles, and below them the files opened last,
//! which are the list itself (`finding/recent.rs`). This is the window with the tiles; it lies above the list while Home is shown.
use super::*;
use super::nav_pins::pin_rows;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};

const HEAD: i32 = 38; // a heading, DIP
const TILE_W: i32 = 200;
const TILE_H: i32 = 58;
const LIST_MIN: i32 = 190; // what is left for the recent files

struct Tile { title: String, path: PathBuf, glyph: &'static str, place: String, cap: Option<(u64, u64)>, drive: bool }
thread_local! {
    static WND: Cell<isize> = const { Cell::new(0) };
    static TILES: RefCell<Vec<Tile>> = const { RefCell::new(Vec::new()) };
    static HOT_TILE: Cell<i32> = const { Cell::new(-1) };
}
const KEY: i32 = 7000; // + tile, for the easing

/// The address of the page: its list is that of the recent files.
pub(crate) fn is(p: &Path) -> bool { p.as_os_str() == RECENT }
pub(crate) fn title() -> &'static str { t!("Главная", "Home", ar: "الرئيسية", ja: "ホーム", pt: "Início", zh: "主页", es: "Inicio", de: "Start", fr: "Accueil", tr: "Ana sayfa", tw: "首頁", ko: "홈", uk: "Головна", pl: "Strona główna") }

pub(crate) unsafe fn create(parent: HWND, inst: windows_sys::Win32::Foundation::HINSTANCE) {
    WND.set(CreateWindowExW(0, w("NovaHome").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 0, 0, parent, 0 as _, inst, ptr::null()) as isize);
}
fn wnd() -> HWND { WND.get() as HWND }

/// Quick access or the drives may have changed.
pub(crate) fn refresh() {
    let cloud = onedrive();
    let folders = pin_rows().into_iter().map(|p| {
        let place = if cloud.as_ref().is_some_and(|c| p.path.starts_with(c)) { "OneDrive".into() }
            else if p.path.to_string_lossy().starts_with(r"\\") { network_label().into() }
            else { t!("Этот компьютер", "Stored locally").to_string() };
        Tile { title: p.title, path: p.path, glyph: if p.glyph == "\u{E718}" { "\u{E8B7}" } else { p.glyph }, place, cap: None, drive: false }
    });
    let roots: Vec<String> = DRIVES.with_borrow(|d| d.iter().map(|d| d.root.clone()).collect());
    let drives = roots.into_iter().filter_map(|root| {
        let (title, kind, cap) = drive_info(&root)?;
        let glyph = if known_local_drive(root.as_bytes()[0]) { "\u{EDA2}" } else { "\u{E8CE}" };
        Some(Tile { title, path: root.into(), glyph, place: cap.map_or_else(|| kind.to_string(), drive_tiles::free_text), cap, drive: true })
    });
    TILES.set(folders.chain(drives).collect());
    if !wnd().is_null() && recent() { unsafe { relayout_pane(wnd()); InvalidateRect(wnd(), ptr::null(), 0); } }
}

/// Where all of it stands: the tiles there is room for, the headings above the folders, the drives and the files, and how high
/// the page is. Without a list below it takes all there is.
struct Plan { tiles: Vec<Option<RECT>>, heads: [Option<i32>; 3], high: i32 }
fn plan(w: i32, h: i32, folders: usize, drives: usize, files: bool) -> Plan {
    let cols = ((w - sc(16)) / sc(TILE_W)).max(1);
    let each = (w - sc(16)) / cols;
    let room = h - if files { sc(HEAD + LIST_MIN) } else { 0 };
    let (mut tiles, mut heads, mut y) = (Vec::new(), [None; 3], 0);
    for (k, n) in [folders, drives].into_iter().enumerate() {
        // the first row of folders is there in any case
        let rows = (n as i32 + cols - 1) / cols;
        let fit = ((room - y - sc(HEAD)) / sc(TILE_H)).max((k == 0) as i32).min(rows);
        if fit > 0 { heads[k] = Some(y); }
        let top = y + sc(HEAD);
        tiles.extend((0..n as i32).map(|i| (i / cols < fit).then(|| {
            let (x, y) = (sc(8) + i % cols * each, top + i / cols * sc(TILE_H));
            rc(x + sc(2), y + sc(2), x + each - sc(2), y + sc(TILE_H - 2))
        })));
        if fit > 0 { y = top + fit * sc(TILE_H); }
    }
    heads[2] = Some(y);
    Plan { tiles, heads, high: if files { (y + sc(HEAD)).min(h) } else { h } }
}
fn planned(w: i32, h: i32) -> Plan {
    let (folders, drives) = TILES.with_borrow(|t| (t.iter().filter(|t| !t.drive).count(), t.iter().filter(|t| t.drive).count()));
    plan(w, h, folders, drives, files())
}
thread_local! {
    static ROOM: Cell<i32> = const { Cell::new(0) }; // the height of the page and the list together
    static FILES: Cell<bool> = const { Cell::new(false) };
}
/// Shows or hides the page in the space of the list and says how much of its height it takes.
pub(crate) unsafe fn place(x: i32, y: i32, w: i32, h: i32) -> i32 {
    if wnd().is_null() { return 0; }
    if !recent() || w <= 0 { ShowWindow(wnd(), SW_HIDE); return 0; }
    ROOM.set(h);
    let high = planned(w, h).high;
    MoveWindow(wnd(), x, y, w, high, 1);
    ShowWindow(wnd(), SW_SHOWNA);
    high
}
/// Does Windows keep a list of recent files? Asked whenever Home is shown.
pub(crate) fn files() -> bool { FILES.get() }
pub(crate) fn set_files(on: bool) { FILES.set(on); }
/// The list shows drives, or there is none: nothing here is for files.
pub(crate) fn no_files(dir: &Path) -> bool { crate::this_pc(dir) && (!searching() || bare()) }
/// Home with tiles only.
pub(crate) fn bare() -> bool { recent() && !files() }
/// The folder of tile `i`.
pub(crate) fn path(i: usize) -> Option<PathBuf> { TILES.with_borrow(|t| t.get(i).map(|t| t.path.clone())) }

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(h, &ps); return; }
    frame_begin();
    fill_rect_solid(dc, &cr, listbg());
    SetBkMode(dc, TRANSPARENT as i32);
    let (f_head, f_name, f_note, f_sign) = (kept_font(13, 600, ui_face()) as HFONT, kept_font(13, 400, ui_face()) as HFONT, kept_font(12, 400, ui_face()) as HFONT, kept_font(30, 400, winrust_common::style::icon_face()) as HFONT);
    let of = SelectObject(dc, f_head);
    let (plan, hot, files) = (planned(cr.right, ROOM.get()), HOT_TILE.get(), files());
    let names = [pins::heading(), drives_label(), t!("Недавние", "Recent")];
    for (y, name) in plan.heads.iter().zip(names).take(if files { 3 } else { 2 }).filter_map(|(y, n)| Some(((*y)?, n))) {
        text(dc, name, rc(sc(16), y + sc(6), cr.right, y + sc(HEAD - 2)), pal().text, DT_LEFT);
    }
    TILES.with_borrow(|all| for (i, (t, r)) in all.iter().zip(&plan.tiles).enumerate() {
        let Some(r) = *r else { continue };
        glow(dc, KEY + i as i32, r, listbg(), lift(), sc(8), hot == i as i32);
        SelectObject(dc, f_sign);
        text(dc, t.glyph, rc(r.left + sc(10), r.top, r.left + sc(46), r.bottom), pal().text, DT_CENTER);
        let (x, right, mid) = (r.left + sc(56), r.right - sc(10), (r.top + r.bottom) / 2);
        let (up, down) = if t.cap.is_some() { (mid - sc(24), mid + sc(6)) } else { (mid - sc(19), mid) };
        SelectObject(dc, f_name);
        text(dc, &t.title, rc(x, up, right, up + sc(19)), pal().text, DT_LEFT);
        if let Some(cap) = t.cap { drive_tiles::usage_bar(dc, rc(x, mid - sc(1), right, mid + sc(3)), listbg(), cap); }
        SelectObject(dc, f_note);
        text(dc, &t.place, rc(x, down, right, down + sc(18)), pal().dim, DT_LEFT);
    });
    if let Some(y) = plan.heads[2].filter(|y| !files && y + sc(HEAD) < cr.bottom) {
        SelectObject(dc, f_note);
        text(dc, t!("Windows не ведёт список недавних файлов", "Recent files are switched off in Windows"), rc(sc(16), y + sc(6), cr.right - sc(16), y + sc(HEAD - 2)), pal().dim, DT_LEFT);
    }
    FRAME.with(|f| f.show(wdc, &cr));
    SelectObject(dc, of);
    frame_end(h);
    EndPaint(h, &ps);
}

unsafe fn at(h: HWND, x: i32, y: i32) -> i32 {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    planned(cr.right, ROOM.get()).tiles.iter().position(|r| r.is_some_and(|r| inside(&r, x, y))).map_or(-1, |i| i as i32)
}

pub(crate) unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    match m {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return 1,
        WM_SIZE => { InvalidateRect(h, ptr::null(), 0); }
        WM_TIMER => { InvalidateRect(h, ptr::null(), 0); }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            let i = at(h, x, y);
            if HOT_TILE.replace(i) != i { InvalidateRect(h, ptr::null(), 0); }
        }
        WM_MOUSELEAVE => { HOT_TILE.set(-1); InvalidateRect(h, ptr::null(), 0); }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
            let i = at(h, x, y);
            if i >= 0 {
                PRESS.set((KEY + i, now()));
                PostMessageW(GetParent(h), crate::wm::WM_UI, if m == WM_LBUTTONDOWN { 33 } else { 34 }, i as isize);
            }
        }
        WM_RBUTTONUP => {
            if let Some(p) = usize::try_from(at(h, x, y)).ok().and_then(path) {
                let mut at = POINT { x, y };
                ClientToScreen(h, &mut at);
                crate::nav_menu(GetParent(h), p, true, at);
            }
        }
        WM_MOUSEWHEEL => { return SendMessageW(ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.list)), m, wp, lp); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tiles_leave_room_for_the_files() {
        set_dpi(96);
        let shown = |p: &Plan| p.tiles.iter().flatten().count();
        let p = plan(820, 600, 6, 4, true);
        assert_eq!((shown(&p), p.high), (10, 38 * 3 + 58 * 3));
        assert!(p.high <= 600 - LIST_MIN);
        let p = plan(820, 600, 60, 4, true);
        assert!(shown(&p) == 20 && p.heads[1].is_none(), "the rest is in the pane on the left");
        let p = plan(150, 200, 6, 4, true);
        assert_eq!((shown(&p), p.high), (1, 38 * 2 + 58), "however small the window is");
        assert_eq!(plan(820, 600, 6, 4, false).high, 600, "without a list it is the whole page");
        let p = plan(820, 600, 6, 4, true);
        let (a, b) = (p.tiles[3].unwrap(), p.tiles[4].unwrap());
        assert!(a.right <= 820 && b.top > a.bottom && b.left < a.left);
        assert!(is(Path::new(RECENT)) && !is(Path::new(THIS_PC)));
    }
}
