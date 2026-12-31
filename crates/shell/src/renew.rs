//! The desktop with its icons is a program of its own. An update renews the bar, and the desktop goes on with the old file, which
//! was only renamed. It is started again when the user says so, and only while it is doing nothing with files. Whoever keeps it
//! running (`wrapper.rs`) starts the new one at once.
use crate::jobs::{Link, Msg};
use smooth_platform::{shell, util};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn desktop() -> Option<u32> {
    let mut pid = 0;
    unsafe {
        let h = FindWindowW(w!("Progman"), w!("nova-desktop-window")).ok()?;
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}

/// Is this the file of a version that was replaced?
fn replaced(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("nova-desktop.old") && name.ends_with(".exe")
}
pub fn old() -> bool {
    shell::active() && desktop().and_then(winrust_common::proc::exe_name).is_some_and(|n| replaced(&n))
}

/// Read and written so far, and everything else that was done with files.
fn work(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut c = IO_COUNTERS::default();
        let ok = GetProcessIoCounters(p, &mut c).is_ok();
        let _ = CloseHandle(p);
        ok.then_some((c.ReadTransferCount + c.WriteTransferCount, c.OtherOperationCount))
    }
}
/// At rest it reads and writes nothing, and only looks around a little.
fn rests(before: (u64, u64), after: (u64, u64)) -> bool {
    after.0.saturating_sub(before.0) < 64 * 1024 && after.1.saturating_sub(before.1) < 400
}
/// Does it show anything but the desktop: a copy that is under way, a question, the properties of a file?
fn shows_more(pid: u32) -> bool {
    struct Look(u32, bool);
    unsafe extern "system" fn one(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(l.0 as *mut Look);
            let (mut pid, mut class) = (0, [0u16; 64]);
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == look.0 && IsWindowVisible(h).as_bool() {
                let n = GetClassNameW(h, &mut class).max(0) as usize;
                look.1 |= !["Progman", "NovaFence", "WorkerW"].contains(&String::from_utf16_lossy(&class[..n]).as_str());
            }
        }
        true.into()
    }
    let mut look = Look(pid, false);
    let _ = unsafe { EnumWindows(Some(one), LPARAM(&mut look as *mut _ as isize)) };
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let mut class = [0u16; 16];
    let n = unsafe {
        let thread = FindWindowW(w!("Progman"), w!("nova-desktop-window")).map_or(0, |h| GetWindowThreadProcessId(h, None));
        // Thread 0 would mean the one in front.
        if thread != 0 && GetGUIThreadInfo(thread, &mut g).is_ok() { GetClassNameW(g.hwndFocus, &mut class).max(0) as usize } else { 0 }
    };
    // A name that is being typed is a part of the desktop's own window.
    look.1 || String::from_utf16_lossy(&class[..n]).eq_ignore_ascii_case("edit")
}

/// Start it again. The answer: is it done, or was it busy?
pub fn start(link: &Link) {
    let link = link.clone();
    util::thread("renew", move || {
        let done = (|| {
            let pid = desktop()?;
            let before = work(pid)?;
            std::thread::sleep(Duration::from_millis(2500));
            if !rests(before, work(pid)?) || shows_more(pid) || desktop() != Some(pid) || !old() {
                return None;
            }
            unsafe {
                let h = FindWindowW(w!("Progman"), w!("nova-desktop-window")).ok()?;
                let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?;
                // Its own way out: it finishes its work with files and leaves the clipboard behind. WM_CLOSE would ask about
                // shutting down. Never by force.
                let ok = PostMessageW(Some(h), WM_DESTROY, WPARAM(0), LPARAM(0)).is_ok() && WaitForSingleObject(p, 15_000) == WAIT_OBJECT_0;
                let _ = CloseHandle(p);
                ok.then_some(())
            }
        })();
        link.send(Msg::Renewed(done.is_some()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_replaced_file_is_old() {
        assert!(replaced("nova-desktop.old.exe") && replaced("Nova-Desktop.old2.exe"));
        assert!(!replaced("nova-desktop.exe") && !replaced("nova-shell.old.exe") && !replaced("nova-desktop.new.exe"));
    }

    #[test]
    fn copying_is_not_resting() {
        assert!(rests((843_650, 86_668), (843_650, 86_718)));
        assert!(!rests((843_650, 86_668), (9_000_000, 86_700)), "a large file");
        assert!(!rests((843_650, 86_668), (843_700, 88_000)), "many small ones");
    }
}
