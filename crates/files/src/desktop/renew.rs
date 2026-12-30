//! After an update the desktop goes on with the old program, whose file was only renamed. The new bar tells it so, and it ends as soon
//! as nobody can lose anything by that. Whoever keeps it running (`wrapper.rs` of the shell) starts the new one at once.
use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

pub(crate) const TIMER: usize = 0x4E57;
/// Nobody has touched mouse or keyboard for this long: no name is being typed, nothing is dragged.
const QUIET_MS: u32 = 4000;

pub(crate) fn msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("NovaDeskRenew").as_ptr()) })
}

/// Does the program at this path run from a file that an update has put aside?
fn put_aside(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or("").to_lowercase();
    name.strip_suffix(".exe").and_then(|n| n.rsplit_once(".old")).is_some_and(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
}

/// From the bar, once it is up in permanent mode.
pub fn renew_desktop() {
    unsafe {
        let h = FindWindowW(w("Progman").as_ptr(), w("nova-desktop-window").as_ptr());
        let mut pid = 0;
        if h.is_null() || GetWindowThreadProcessId(h, &mut pid) == 0 { return; }
        if winrust_common::proc::exe_path(pid).is_some_and(|p| put_aside(&p)) { PostMessageW(h, msg(), 0, 0); }
    }
}

/// `TIMER`: is this a good moment?
pub(crate) unsafe fn tick(h: HWND) {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let quiet = GetLastInputInfo(&mut last) != 0 && windows_sys::Win32::System::SystemInformation::GetTickCount().wrapping_sub(last.dwTime) >= QUIET_MS;
    let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..std::mem::zeroed() };
    let menu = GetGUIThreadInfo(windows_sys::Win32::System::Threading::GetCurrentThreadId(), &mut gui) != 0 && gui.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE) != 0;
    if !quiet || menu || crate::actions::at_work() || IsWindowEnabled(h) == 0 { return; }
    KillTimer(h, TIMER);
    DestroyWindow(h);
}

#[cfg(test)]
mod tests {
    use super::put_aside;
    #[test]
    fn only_a_program_an_update_has_renamed_gives_way() {
        for p in [r"C:\N\nova-desktop.old.exe", r"C:\N\nova-desktop.old2.exe", r"C:\N\Nova-Desktop.OLD11.exe"] { assert!(put_aside(p), "{p}"); }
        for p in [r"C:\N\nova-desktop.exe", r"C:\a.old.exe\nova-desktop.exe", r"C:\N\nova.older.exe", ""] { assert!(!put_aside(p), "{p}"); }
    }
}
