//! Each window of the tool, by its kind.
use crate::colours::{BACK, FIELD, LINE, TEXT, brush, modules, real};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, PCWSTR, w};

pub unsafe fn start() {}
/// A window that was there before, and all in it.
pub unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
    dress(h);
    EnumChildWindows(h, Some(child), 0);
    RedrawWindow(h, std::ptr::null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
    1
}
unsafe extern "system" fn child(h: HWND, _: LPARAM) -> BOOL {
    dress(h);
    1
}
/// After a window has dealt with a message.
pub unsafe extern "system" fn after(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = &*(l as *const CWPRETSTRUCT);
        if m.message == WM_CREATE || m.message == WM_INITDIALOG {
            dress(m.hwnd);
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = GetClassNameW(h, b.as_mut_ptr(), b.len() as i32) as usize;
    String::from_utf16_lossy(&b[..n])
}
unsafe fn theme(h: HWND, name: PCWSTR) {
    SetWindowTheme(h, name, std::ptr::null());
}
unsafe fn dress(h: HWND) {
    modules();
    let kind = class(h);
    match kind.as_str() {
        "SysTreeView32" => {
            theme(h, w!("DarkMode_Explorer"));
            SendMessageW(h, TVM_SETBKCOLOR, 0, BACK as _);
            SendMessageW(h, TVM_SETTEXTCOLOR, 0, TEXT as _);
            SendMessageW(h, TVM_SETLINECOLOR, 0, LINE as _);
        }
        "SysListView32" => {
            theme(h, w!("DarkMode_Explorer"));
            SendMessageW(h, LVM_SETBKCOLOR, 0, BACK as _);
            SendMessageW(h, LVM_SETTEXTBKCOLOR, 0, BACK as _);
            SendMessageW(h, LVM_SETTEXTCOLOR, 0, TEXT as _);
            SetWindowSubclass(h, Some(list), 7, 0);
        }
        "SysHeader32" => theme(h, w!("DarkMode_ItemsView")),
        "ListBox" | "ComboLBox" | "ScrollBar" | "RICHEDIT50W" | "RichEdit20W" => theme(h, w!("DarkMode_Explorer")),
        "Button" | "Edit" | "ComboBox" | "ComboBoxEx32" | "SysTabControl32" | "msctls_progress32" | "ToolbarWindow32" | "ReBarWindow32" | "msctls_statusbar32"
        | "msctls_trackbar32" | "msctls_updown32" | "SysLink" | "Static" | "tooltips_class32" => theme(h, w!("DarkMode_DarkTheme")),
        "#32770" => {
            EnableThemeDialogTexture(h, 1); // off
        }
        _ => {}
    }
    SetWindowSubclass(h, Some(framed), 8, 0);
    if GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD == 0 {
        let on = 1i32;
        DwmSetWindowAttribute(h, 20, &on as *const _ as _, 4);
    }
    // What a window is wiped with may be only the number of a colour.
    let b = GetClassLongPtrW(h, GCLP_HBRBACKGROUND) as HBRUSH;
    if real(b) != b {
        SetClassLongPtrW(h, GCLP_HBRBACKGROUND, real(b) as isize);
    }
    if !matches!(kind.as_str(), "Edit" | "ListBox" | "SysListView32" | "SysTreeView32" | "SysHeader32") {
        SetWindowSubclass(h, Some(holder), 7, 0);
    }
}
unsafe fn wipe(h: HWND, dc: HDC, colour: u32) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    FillRect(dc, &r, brush(colour));
}

/// A window that holds others: it says what colours they have.
unsafe extern "system" fn holder(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    match m {
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSCROLLBAR | WM_CTLCOLORMSGBOX => {
            let was = DefSubclassProc(h, m, w, l);
            let field = matches!(m, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
            let dc = w as HDC;
            // A colour that is meant to be seen, such as a red warning, stays.
            let text = GetTextColor(dc);
            if text == 0 || text == GetSysColor(COLOR_WINDOWTEXT) || text == GetSysColor(COLOR_BTNTEXT) || was == 0 {
                SetTextColor(dc, TEXT);
            }
            SetBkColor(dc, if field { FIELD } else { BACK });
            return brush(if field { FIELD } else { BACK }) as LRESULT;
        }
        WM_ERASEBKGND if class(h) == "#32770" => {
            wipe(h, w as HDC, BACK);
            return 1;
        }
        MENU_BAR if menu_bar(h, l) => return 0,
        MENU_ITEM if menu_item(l) => return 0,
        WM_NCPAINT | WM_NCACTIVATE => {
            let r = DefSubclassProc(h, m, w, l);
            under_the_menu(h);
            return r;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(holder), id);
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
/// The frame around a list or a field, which Windows draws in its own light colours.
unsafe extern "system" fn framed(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(framed), id);
    }
    let r = DefSubclassProc(h, m, w, l);
    let wide = GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_CLIENTEDGE | WS_EX_STATICEDGE) != 0;
    if m == WM_NCPAINT && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD != 0 && (wide || GetWindowLongW(h, GWL_STYLE) as u32 & WS_BORDER != 0) {
        let (mut q, mut c) = (RECT::default(), RECT::default());
        GetWindowRect(h, &mut q);
        GetClientRect(h, &mut c);
        MapWindowPoints(h, null_mut(), &mut c as *mut _ as _, 2);
        let deep = (c.left - q.left).clamp(1, 4);
        OffsetRect(&mut q, -q.left, -q.top);
        let dc = GetWindowDC(h);
        FrameRect(dc, &q, brush(LINE));
        for _ in 1..deep {
            InflateRect(&mut q, -1, -1);
            FrameRect(dc, &q, brush(BACK));
        }
        ReleaseDC(h, dc);
    }
    r
}
/// The titles of the columns ask their list for their colour.
unsafe extern "system" fn list(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, _: usize) -> LRESULT {
    match m {
        WM_NOTIFY if (*(l as *const NMHDR)).code == NM_CUSTOMDRAW && class((*(l as *const NMHDR)).hwndFrom) == "SysHeader32" => {
            let d = &*(l as *const NMCUSTOMDRAW);
            match d.dwDrawStage {
                CDDS_PREPAINT => return CDRF_NOTIFYITEMDRAW as _,
                CDDS_ITEMPREPAINT => {
                    SetTextColor(d.hdc, TEXT);
                    return CDRF_DODEFAULT as _;
                }
                _ => {}
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(list), id);
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}

// The menu bar. Windows sends these two to whoever draws it, without a name for them.
const MENU_BAR: u32 = 0x91;
const MENU_ITEM: u32 = 0x92;
#[repr(C)]
struct Bar {
    menu: HMENU,
    dc: HDC,
    flags: u32,
}
#[repr(C)]
struct Item {
    draw: DRAWITEMSTRUCT,
    bar: Bar,
    place: i32,
}
unsafe fn menu_bar(h: HWND, l: LPARAM) -> bool {
    let b = &*(l as *const Bar);
    let (mut i, mut r) = (MENUBARINFO { cbSize: size_of::<MENUBARINFO>() as u32, ..std::mem::zeroed() }, RECT::default());
    if GetMenuBarInfo(h, OBJID_MENU, 0, &mut i) == 0 || GetWindowRect(h, &mut r) == 0 {
        return false;
    }
    let mut q = i.rcBar;
    OffsetRect(&mut q, -r.left, -r.top);
    FillRect(b.dc, &q, brush(BACK));
    true
}
unsafe fn menu_item(l: LPARAM) -> bool {
    let i = &*(l as *const Item);
    let mut text = [0u16; 128];
    let n = GetMenuStringW(i.bar.menu, i.place as u32, text.as_mut_ptr(), text.len() as i32, MF_BYPOSITION);
    if n <= 0 {
        return false;
    }
    let s = i.draw.itemState;
    let mut r = i.draw.rcItem;
    FillRect(i.bar.dc, &r, brush(if s & (ODS_HOTLIGHT | ODS_SELECTED) != 0 { LINE } else { BACK }));
    SetBkMode(i.bar.dc, TRANSPARENT as i32);
    SetTextColor(i.bar.dc, if s & (ODS_GRAYED | ODS_DISABLED | ODS_INACTIVE) != 0 { 0x8c8c8c } else { TEXT });
    DrawTextW(i.bar.dc, text.as_ptr(), n, &mut r, DT_CENTER | DT_SINGLELINE | DT_VCENTER | if s & ODS_NOACCEL != 0 { DT_HIDEPREFIX } else { 0 });
    true
}
/// Windows leaves a light line under the menu bar.
unsafe fn under_the_menu(h: HWND) {
    if GetMenu(h).is_null() || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD != 0 {
        return;
    }
    let (mut c, mut r) = (RECT::default(), RECT::default());
    GetClientRect(h, &mut c);
    MapWindowPoints(h, null_mut(), &mut c as *mut _ as _, 2);
    GetWindowRect(h, &mut r);
    OffsetRect(&mut c, -r.left, -r.top);
    (c.bottom, c.top) = (c.top, c.top - 1);
    let dc = GetWindowDC(h);
    FillRect(dc, &c, brush(BACK));
    ReleaseDC(h, dc);
}
