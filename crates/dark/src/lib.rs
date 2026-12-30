//! Makes the old windows of Windows' own tools dark. Windows has dark buttons, fields, tabs and lists of its own; these
//! tools never ask for them. This is loaded into them, and only into them: a program that is not on the list gets nothing.
#![allow(unsafe_op_in_unsafe_fn)]
mod colours;
mod tools;
mod windows;

use std::cell::Cell;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Is this one of the tools, and is it the one with the pages of the Control Panel?
fn here() -> Option<bool> {
    use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
    let (mut path, mut dir) = ([0u16; 1024], [0u16; 300]);
    unsafe {
        let n = GetModuleFileNameW(std::ptr::null_mut(), path.as_mut_ptr(), path.len() as u32) as usize;
        let m = GetWindowsDirectoryW(dir.as_mut_ptr(), dir.len() as u32) as usize;
        let (path, dir) = (String::from_utf16_lossy(&path[..n]), String::from_utf16_lossy(&dir[..m.min(dir.len())]));
        let line = windows_sys::Win32::System::Environment::GetCommandLineW();
        let line = String::from_utf16_lossy(std::slice::from_raw_parts(line, (0..).take_while(|i| *line.add(*i) != 0).count()));
        // Where Vain Tools paints already, two would only get in each other's way.
        let taken = !GetModuleHandleW(windows_sys::core::w!("VainWindows.dll")).is_null();
        let page = tools::host(&path, &dir, &line);
        (!taken && (page || tools::listed(&path, &dir))).then_some(page)
    }
}

static ON: AtomicBool = AtomicBool::new(false);
static PAGES: AtomicBool = AtomicBool::new(false);
thread_local! { static MINE: Cell<bool> = const { Cell::new(false) }; }

/// Are we in the program that shows the pages of the Control Panel?
pub fn pages() -> bool {
    PAGES.load(SeqCst)
}

/// The hook Nova sets on the threads of such a tool. The first message brings all of it up, for each thread on its own:
/// what a window needs can only be done by the thread it belongs to.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn NovaDark(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Some(page) = here().filter(|_| first()) {
            PAGES.store(page, SeqCst);
            // It stays for as long as the tool runs, also when Nova ends.
            let mut me = std::ptr::null_mut();
            GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, NovaDark as *const () as _, &mut me);
            colours::start();
            ON.store(true, SeqCst);
        }
    });
    if ON.load(SeqCst) && !MINE.replace(true) {
        watch();
        EnumThreadWindows(GetCurrentThreadId(), Some(windows::each), 0);
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}
/// Nova may have been renewed while the tool was open. Two of us would each take the other for a part of the tool.
unsafe fn first() -> bool {
    let name: Vec<u16> = format!("Local\\NovaDark in {}\0", GetCurrentProcessId()).encode_utf16().collect();
    // Kept for as long as the tool runs.
    let m = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    !m.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
}
unsafe fn watch() {
    SetWindowsHookExW(WH_CALLWNDPROCRET, Some(windows::after), std::ptr::null_mut(), GetCurrentThreadId());
}
#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(_: HINSTANCE, why: u32, _: *mut std::ffi::c_void) -> i32 {
    // A new thread of the tool may have windows too.
    if why == 2 && ON.load(SeqCst) && !MINE.replace(true) {
        watch();
    }
    1
}
