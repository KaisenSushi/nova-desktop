#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::path::Path;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};

// ---------- layout and hit testing ----------

pub(crate) struct Layout { pub(crate) tabs: Vec<RECT>, pub(crate) close: Vec<RECT>, pub(crate) tabs_prev: RECT, pub(crate) tabs_next: RECT, pub(crate) tab_first: usize, pub(crate) tab_visible: usize, pub(crate) plus: RECT, pub(crate) back: RECT, pub(crate) fwd: RECT, pub(crate) up: RECT, pub(crate) reload: RECT, pub(crate) new: RECT, pub(crate) share: RECT, pub(crate) sort: RECT, pub(crate) pill: RECT, pub(crate) search: RECT, pub(crate) view: RECT, pub(crate) side: RECT, pub(crate) more: RECT, pub(crate) cmds: Vec<RECT> }

impl Layout {
    pub(crate) fn can_prev(&self) -> bool { self.tabs_prev.right > self.tabs_prev.left && self.tab_first > 0 }
    pub(crate) fn can_next(&self) -> bool { self.tabs_next.right > self.tabs_next.left && self.tab_first + self.tab_visible < self.tabs.len() }
}

pub(crate) fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }

/// Width of a button with words on it: glyph, the translated label and, except for Details, the drop-down chevron.
pub(crate) fn label_w(key: i32) -> i32 {
    let i = match key { NEW => 0, VIEW => 1, SIDE => 2, _ => 3 };
    LABEL_W.with(|c| {
        let mut all = c.get();
        if all[i] > 0 { return all[i]; }
        let text_w = unsafe {
            let dc = GetDC(ptr::null_mut());
            let f = font(13, 400, ui_face()) as HFONT;
            let old = SelectObject(dc, f);
            let label = w(button_label(key));
            let mut sz: SIZE = std::mem::zeroed();
            GetTextExtentPoint32W(dc, label.as_ptr(), label.len() as i32 - 1, &mut sz);
            SelectObject(dc, old);
            DeleteObject(f);
            ReleaseDC(ptr::null_mut(), dc);
            sz.cx
        };
        all[i] = text_w + sc(if key == SIDE { 46 } else { 60 });
        c.set(all);
        all[i]
    })
}
pub(crate) fn button_label(key: i32) -> &'static str {
    match key { NEW => new_label(), VIEW => crate::viewmode::title(), SIDE => t!("Сведения", "Details"), _ => t!("Сортировка", "Sort") }
}

/// Where the chrome begins in the window `h` or in the one around its child `h`: the tabs lie on the title bar.
pub(crate) fn bar_height(h: HWND) -> i32 {
    winrust_common::caption::room(unsafe { GetAncestor(h, GA_ROOT) }).map_or(0, |r| r.0)
}
pub(crate) fn chrome_height() -> i32 { sc(CHROME_H) }

/// Puts the chrome in its place, all but where the buttons of the window are.
pub(crate) unsafe fn place_chrome(chrome: HWND, cw: i32) {
    let buttons = winrust_common::caption::room(GetAncestor(chrome, GA_ROOT)).map_or(0, |r| r.1);
    BUTTONS_W.set(buttons);
    let all = CreateRectRgn(0, 0, cw, chrome_height());
    let hole = CreateRectRgn(cw - buttons, 0, cw, sc(TAB_ROW));
    CombineRgn(all, all, hole, RGN_DIFF);
    DeleteObject(hole);
    SetWindowRgn(chrome, all, 1); // it belongs to the window from here on
    MoveWindow(chrome, 0, bar_height(chrome), cw, chrome_height(), 1);
}
/// How much of the row of tabs is not for tabs: the buttons, and a place to take hold of the window.
pub(crate) fn no_tabs() -> i32 { match BUTTONS_W.get() { 0 => 0, w => w + sc(40) } }

pub(crate) fn layout(cw: i32, n: usize) -> Layout {
    let active = ST.with(|s| s.try_borrow().map_or(0, |s| s.active));
    let TabStrip { tabs, close, prev: tabs_prev, next: tabs_next, plus, first: tab_first, visible: tab_visible } = layout_tabs(cw, n, active);
    let (bs, gap, hidden) = (sc(36), sc(4), rc(0, 0, 0, 0));
    let step = bs + gap;
    let pad = sc(8).min(((cw - bs) / 2).max(0));
    let words = cw >= sc(680); // room for a search box and for labels

    // First row: where one is and has been, and the search.
    let (y0, y1) = (sc(TAB_ROW + 6), sc(TAB_ROW + 42));
    let search = rc(cw - pad - if words { (cw / 4).clamp(sc(180), sc(300)) } else { bs }, y0, cw - pad, y1);
    let room = search.left - sc(8) - pad - sc(96); // the address stays usable
    let shown = (room / step).clamp(1, 4);
    let mut left = pad;
    // Up is worth more than Forward, though it stands behind it.
    let [back, fwd, up, reload] = [0, 2, 1, 3].map(|rank| {
        if rank >= shown { return hidden; }
        let x = left;
        left += step;
        rc(x, y0, x + bs, y1)
    });
    let pill = rc(left + gap, y0, (search.left - sc(8)).max(left + gap), y1);

    // Second row: what can be done here.
    let (y0, y1) = (sc(TAB_ROW + 48), sc(TAB_ROW + 84));
    let (can_new, drives) = ST.with(|s| s.try_borrow().map_or((false, false), |s| (can_create(&s.dir), home::no_files(&s.dir))));
    let between = sc(9);
    let mut free = cw - 2 * pad - 2 * between;
    let mut take = |wide: i32| {
        [if words { wide } else { bs }, bs].into_iter().find(|&w| w <= free).map_or(0, |w| { free -= w + gap; w })
    };
    let (more_w, side_w, view_w) = (take(bs).max(bs), take(label_w(SIDE)), take(label_w(VIEW)));
    let new_w = if can_new { take(label_w(NEW)) } else { 0 };
    let sort_w = if drives { 0 } else { take(label_w(SORT)) };
    // Share stands before Delete, and only where all of them have room
    let count = if drives { 0 } else { ((free + gap) / step).clamp(0, SHOWN_CMDS) };
    let share_w = if count == SHOWN_CMDS && free + gap >= (SHOWN_CMDS + 1) * step { bs } else { 0 };
    let mut x = pad;
    let mut put = |w: i32, after: i32| {
        if w <= 0 { return hidden; }
        let r = rc(x, y0, x + w, y1);
        x += w + after;
        r
    };
    let new = put(new_w, gap + between);
    let mut share = hidden;
    let cmds: Vec<RECT> = (0..count).map(|i| {
        if i + 1 == SHOWN_CMDS { share = put(share_w, gap); }
        put(bs, if i + 1 == count { gap + between } else { gap })
    }).collect();
    let sort = put(sort_w, gap);
    let view = put(view_w, gap);
    let more = put(more_w, gap);
    let side = if side_w > 0 { rc(cw - pad - side_w, y0, cw - pad, y1) } else { hidden };
    Layout { tabs, close, tabs_prev, tabs_next, tab_first, tab_visible, plus, back, fwd, up, reload, new, share, sort, pill, search, view, side, more, cmds }
}

/// A narrow window has only the address for paths and for searching.
pub(crate) fn search_box(l: &Layout) -> bool { l.search.right - l.search.left > sc(36) }
/// Is what is searched for typed into a box of its own?
pub(crate) fn in_search_box(l: &Layout) -> bool { asking() && search_box(l) }
/// Is there room for the chip `w` wide beside what is typed?
pub(crate) fn chip_fits(l: &Layout, w: i32) -> bool { search_box(l) || l.pill.right - l.pill.left - sc(40) - w - sc(16) >= sc(96) }
/// The box that is typed into now.
pub(crate) fn typing_box(l: &Layout) -> RECT { if in_search_box(l) { l.search } else { l.pill } }

pub(crate) fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// The tab under (x, y), the chrome's client coordinates: files dragged over the tabs go there.
pub unsafe fn tab_at(chrome: HWND, x: i32, y: i32) -> Option<usize> {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(chrome, &mut r);
    let n = ST.with(|c| c.try_borrow().map_or(1, |s| s.tabs.len()));
    layout(r.right, n).tabs.iter().position(|t| inside(t, x, y))
}

/// The other explorer window under the screen point `sp` (None: empty desktop, another app, or this same window).
pub(crate) unsafe fn other_explorer_at(sp: POINT, own: HWND) -> HWND {
    let hit = WindowFromPoint(sp);
    if hit.is_null() { return ptr::null_mut(); }
    let root = GetAncestor(hit, GA_ROOT);
    if root.is_null() || root == own { return ptr::null_mut(); }
    let mut cls = [0u16; 32];
    let n = GetClassNameW(root, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    if String::from_utf16_lossy(&cls[..n.min(cls.len())]) == "NovaExplorer" { root } else { ptr::null_mut() }
}

/// Tells another explorer window that a dragged tab is over it at screen point `sp`; Some(slot) = it accepted the drop.
pub(crate) unsafe fn send_tab_hover(target: HWND, sp: POINT) -> Option<usize> {
    if target.is_null() { return None; }
    let mut res = 0usize;
    let ok = SendMessageTimeoutW(target, WM_TAB_DRAG, sp.x as isize as usize, sp.y as isize, SMTO_ABORTIFHUNG, 500, &mut res) != 0 && res > 0;
    ok.then(|| res - 1)
}

pub(crate) unsafe fn send_tab_leave(target: HWND) {
    if target.is_null() { return; }
    let mut res = 0usize;
    let _ = SendMessageTimeoutW(target, WM_TAB_DRAG_LEAVE, 0, 0, SMTO_ABORTIFHUNG, 300, &mut res);
}

/// Hands `dir` to the other window `target`, to become its tab at `slot`; true when it took it.
pub(crate) unsafe fn send_tab_move(target: HWND, slot: usize, dir: &Path) -> bool {
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    let text = format!("{slot}\0{}", dir.to_string_lossy());
    let wide: Vec<u16> = text.encode_utf16().collect();
    let c = COPYDATASTRUCT { dwData: TAB_MOVE_MAGIC, cbData: (wide.len() * 2) as u32, lpData: wide.as_ptr() as *mut _ };
    let mut res = 0usize;
    SendMessageTimeoutW(target, WM_COPYDATA, 0, &c as *const _ as isize, SMTO_ABORTIFHUNG, 3000, &mut res) != 0 && res == 1
}

/// Hover of a dragged tab from another explorer window: marks the gap in this window's tab bar (or the end when over the
/// list). Returns the insert slot, or None when the point is outside this window.
pub unsafe fn remote_tab_drag(h: HWND, sx: i32, sy: i32) -> Option<usize> {
    let (chrome, n) = ST.with_borrow(|st| (st.tab, st.tabs.len()));
    if chrome.is_null() { return None; }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut wr);
    if sx < wr.left || sx >= wr.right || sy < wr.top || sy >= wr.bottom {
        clear_remote_tab_drag(h);
        return None;
    }
    let mut p = POINT { x: sx, y: sy };
    ScreenToClient(chrome, &mut p);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(chrome, &mut cr);
    let slot = if p.y >= 0 && p.y < sc(TAB_ROW) { tab_gap(&layout(cr.right, n).tabs, p.x) } else { n };
    if REMOTE_HOVER.replace(Some(slot)) != Some(slot) { InvalidateRect(chrome, ptr::null(), 0); }
    Some(slot)
}

pub unsafe fn clear_remote_tab_drag(_h: HWND) {
    if REMOTE_HOVER.replace(None).is_some() {
        let chrome = ST.with_borrow(|st| st.tab);
        if !chrome.is_null() { InvalidateRect(chrome, ptr::null(), 0); }
    }
}

pub(crate) fn hit(l: &Layout, x: i32, y: i32) -> i32 {
    for (i, c) in l.close.iter().enumerate() { if inside(c, x, y) && l.tabs.len() > 1 { return CLOSE + i as i32; } }
    for (i, t) in l.tabs.iter().enumerate() { if inside(t, x, y) { return TAB + i as i32; } }
    for (k, r) in [(BACK, &l.back), (FWD, &l.fwd), (UP, &l.up), (RELOAD, &l.reload), (NEW, &l.new), (SHARE, &l.share), (SORT, &l.sort), (SEARCH, &l.search), (VIEW, &l.view), (SIDE, &l.side), (MORE, &l.more), (TABS_PREV, &l.tabs_prev), (TABS_NEXT, &l.tabs_next), (PLUS, &l.plus)] {
        if inside(r, x, y) { return k; }
    }
    for (i, r) in l.cmds.iter().enumerate() { if inside(r, x, y) { return CMD + i as i32; } }
    let sr = SCOPE_RECT.get();
    if (asking() || searching()) && sr.right > sr.left && inside(&sr, x, y) { return SCOPE; }
    NONE
}

/// A toolbar button on the screen; None while it is not shown.
pub fn button_on_screen(key: i32) -> Option<RECT> {
    let (chrome, n) = ST.with(|c| c.try_borrow().ok().map(|st| (st.tab, st.tabs.len())))?;
    if chrome.is_null() { return None; }
    unsafe {
        let (mut wr, mut cr): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        GetWindowRect(chrome, &mut wr);
        GetClientRect(chrome, &mut cr);
        let r = key_rect(&layout(cr.right, n), key)?;
        (r.right > r.left).then(|| rc(wr.left + r.left, wr.top + r.top, wr.left + r.right, wr.top + r.bottom))
    }
}

/// Runs `open`, whose menu then opens under the toolbar button `key`: from its left edge, or for the buttons at the right
/// end up to their right edge, so that the menu stays over the window.
pub fn under_button<T>(key: i32, open: impl FnOnce() -> T) -> T {
    menu::under(button_on_screen(key).map(|r| (r, key == SIDE)), open)
}

/// Puts the address box inside the pill.
pub fn place_edit(chrome: HWND) {
    unsafe {
        let Some((edit, dir, n)) = ST.with(|c| c.try_borrow().ok().map(|s| (s.edit, s.dir.clone(), s.tabs.len()))) else { return };
        if edit.is_null() { return; }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(chrome, &mut r);
        let l = layout(r.right, n.max(1));
        let (p, own) = (typing_box(&l), in_search_box(&l));
        let left = sc(if own { 12 } else { 40 });
        // as high as its text, so that this sits in the middle like the painted path
        let eh = winrust_common::caret::line_height(edit);
        let right_pad = if own {
            sc(38)
        } else if asking() || searching() {
            scope_chip_metrics(chrome, &dir).map_or(sc(16), |(_, w)| w + sc(16))
        } else {
            sc(16)
        };
        MoveWindow(edit, p.left + left, (p.top + p.bottom - eh) / 2, (p.right - p.left - left - right_pad).max(0), eh, 1);
        if GetFocus() != edit { ShowWindow(edit, SW_HIDE); } // the path parts are painted instead until the pill is clicked
    }
}
