//! Makes the old windows of Windows' own tools dark. Windows has dark buttons, fields, tabs and lists of its own; these
//! tools never ask for them. This is loaded into them, and only into them: a program that is not on the list gets nothing.
#![allow(unsafe_op_in_unsafe_fn)]
mod colours;
mod windows;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The only programs this does anything in, all of them in the folder of Windows.
pub const TOOLS: &[&str] = &[
    "mmc.exe", "regedit.exe", "control.exe", "rundll32.exe", "msinfo32.exe", "cleanmgr.exe", "dfrgui.exe", "msconfig.exe", "dxdiag.exe", "odbcad32.exe",
    "perfmon.exe", "resmon.exe", "eudcedit.exe", "charmap.exe", "fsquirt.exe", "colorcpl.exe", "optionalfeatures.exe", "systempropertiesadvanced.exe",
    "systempropertiescomputername.exe", "systempropertieshardware.exe", "systempropertiesperformance.exe", "systempropertiesprotection.exe", "systempropertiesremote.exe",
];
/// Is the program at this path one of them, and Windows' own?
pub fn listed(path: &str, windows: &str) -> bool {
    let (path, windows) = (path.to_lowercase(), windows.trim_end_matches('\\').to_lowercase());
    let Some(rest) = path.strip_prefix(&windows).and_then(|r| r.strip_prefix('\\')) else { return false };
    TOOLS.contains(&rest.strip_prefix("system32\\").unwrap_or(rest))
}
fn here() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
    let (mut path, mut dir) = ([0u16; 1024], [0u16; 300]);
    unsafe {
        let n = GetModuleFileNameW(std::ptr::null_mut(), path.as_mut_ptr(), path.len() as u32) as usize;
        let m = GetWindowsDirectoryW(dir.as_mut_ptr(), dir.len() as u32) as usize;
        listed(&String::from_utf16_lossy(&path[..n]), &String::from_utf16_lossy(&dir[..m.min(dir.len())]))
    }
}

static ON: AtomicBool = AtomicBool::new(false);

/// The hook Nova sets on a thread of such a tool. The first message brings all of it up.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn NovaDark(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if !ON.load(SeqCst) && here() && !ON.swap(true, SeqCst) {
        start();
    }
    CallNextHookEx(std::ptr::null_mut(), code, w, l)
}
unsafe fn start() {
    // It stays for as long as the tool runs, also when Nova ends.
    let mut me = std::ptr::null_mut();
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, NovaDark as *const () as _, &mut me);
    colours::start();
    windows::start();
    let process = GetCurrentProcessId();
    let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..std::mem::zeroed() };
    let mut more = Thread32First(all, &mut t);
    while more != 0 {
        if t.th32OwnerProcessID == process {
            watch(t.th32ThreadID);
            EnumThreadWindows(t.th32ThreadID, Some(windows::each), 0);
        }
        more = Thread32Next(all, &mut t);
    }
    CloseHandle(all);
}
unsafe fn watch(thread: u32) {
    SetWindowsHookExW(WH_CALLWNDPROCRET, Some(windows::after), std::ptr::null_mut(), thread);
}
#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(_: HINSTANCE, why: u32, _: *mut std::ffi::c_void) -> i32 {
    // A new thread of the tool may have windows too.
    if why == 2 && ON.load(SeqCst) {
        watch(GetCurrentThreadId());
    }
    1
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_tools_of_windows() {
        let w = r"C:\Windows";
        for p in [r"C:\Windows\System32\mmc.exe", r"c:\windows\regedit.exe", r"C:\WINDOWS\system32\rundll32.exe"] {
            assert!(super::listed(p, w), "{p}");
        }
        for p in [r"C:\Games\mmc.exe", r"C:\Windows\explorer.exe", r"C:\WindowsX\System32\mmc.exe", r"C:\Windows\System32\evil\mmc.exe", r"C:\Riot Games\VALORANT\live\VALORANT.exe", r"C:\Windows\Temp\regedit.exe", ""] {
            assert!(!super::listed(p, w), "{p}");
        }
    }
}
