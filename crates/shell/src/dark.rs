//! Windows' own old tools in dark: the Device Manager, the Registry Editor, Sound and the like. A small library does it
//! (`crates/dark`), and it has to be inside such a tool for that. It goes into the programs on its list and no others,
//! and is not loaded while a game with an anti-cheat runs.
//!
//! Many of the tools run as an administrator. So the helper that loads it does too, and both files lie where only an
//! administrator can change them.
use crate::install::{protected, put};
use crate::permanent::Outcome;
use crate::win;
use smooth_core::i18n::tr;
use smooth_platform::{task, util};
use std::cell::RefCell;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "../../dark/src/tools.rs"]
mod tools;

pub const WATCH: &str = "--dark";
pub const ON: &str = "--dark-on";
pub const OFF: &str = "--dark-off";
const TASK: &str = "Nova dark";
const HELPER: &str = "nova-dark.exe";
/// Empty where it was built without the library, as the tests are.
static LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dark.dll"));

pub fn possible() -> bool {
    !LIBRARY.is_empty()
}
/// Is it set up for this user?
pub fn on() -> bool {
    there_for_anyone() && task::on(TASK)
}
pub fn there_for_anyone() -> bool {
    protected(HELPER).exists()
}
/// Is what is set up of this version? An update from the settings cannot renew it: that needs an administrator.
pub fn current() -> bool {
    library().exists()
}
/// A name for each version: the one before may still be in use.
fn library() -> PathBuf {
    protected(&format!("nova-dark-{}.dll", &util::sha256(LIBRARY)[..12]))
}
/// Nova has started.
pub fn run() {
    util::thread("dark", || {
        if on() {
            let _ = task::run(TASK);
        }
    });
}
/// Where the library reads how it shall look.
const LOOK: &str = r"Software\Nova Desktop\Dark";
/// Write that down: black, or glass and how dark. It counts for the next window that opens.
pub fn look(l: &smooth_core::config::Look) {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    let _ = util::reg_set_u32(HKEY_CURRENT_USER, LOOK, "Glass", glass(l));
}
fn glass(l: &smooth_core::config::Look) -> u32 {
    let on = l.old_tools == smooth_core::config::OldTools::Glass;
    // Text lies right on it, so it is never quite clear.
    if on { (((0.35 + 0.6 * l.tint.clamp(0.0, 1.0)) * 255.0) as u32) << 24 } else { 0 }
}
/// From the settings.
pub fn ask(on: bool) -> Outcome {
    let user = crate::permanent::user().unwrap_or_default();
    crate::permanent::ask_with(&format!("{} {user}", if on { ON } else { OFF }))
}
pub fn text(o: Outcome) -> &'static str {
    match o {
        Outcome::Done | Outcome::Refused => "",
        Outcome::Account => o.text(),
        _ => tr("Windows did not allow it. Nothing was changed."),
    }
}

// These need an administrator.

/// `user` is who asked. Somebody else may have lent the permission, and then the task would be theirs.
pub fn set(on: bool, user: &str) -> Outcome {
    if crate::permanent::user().as_deref() != Some(user) {
        return Outcome::Account;
    }
    if !winrust_common::proc::elevated() || on && !possible() {
        return Outcome::Failed;
    }
    if !on {
        remove();
        return Outcome::Done;
    }
    end();
    let there = || -> Result<()> {
        let to = protected(HELPER);
        let failed = |e: std::io::Error| Error::new(E_FAIL, e.to_string());
        std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(failed)?;
        put(&std::env::current_exe().map_err(failed)?, &to)?;
        let lib = library();
        if std::fs::read(&lib).ok().as_deref() != Some(LIBRARY) {
            std::fs::write(&lib, LIBRARY).map_err(failed)?;
        }
        task::add_high(TASK, &to.to_string_lossy(), WATCH)?;
        task::run(TASK)
    };
    if there().is_err() {
        remove();
        return Outcome::Failed;
    }
    sweep(Some(library()));
    Outcome::Done
}
/// Of this version from now on, if it is there at all.
pub fn renew() {
    if on() && possible() {
        set(true, &crate::permanent::user().unwrap_or_default());
    }
}
pub fn remove() {
    end();
    let _ = task::remove(TASK);
    gone(protected(HELPER));
    gone(protected("nova-dark.old.exe"));
    sweep(None);
    let _ = std::fs::remove_dir(protected("")); // only if nothing else is in it
}
/// What the user has written down for it.
pub fn forget() {
    util::reg_delete_tree(windows::Win32::System::Registry::HKEY_CURRENT_USER, LOOK);
}
/// A file that a tool still has open goes with the next start of Windows.
fn gone(f: PathBuf) {
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    if std::fs::remove_file(&f).is_err() && f.exists() {
        let _ = unsafe { MoveFileExW(&HSTRING::from(f.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
    }
}
fn end() {
    let _ = Command::new("taskkill.exe").args(["/F", "/IM", HELPER]).creation_flags(CREATE_NO_WINDOW.0).status();
    std::thread::sleep(Duration::from_millis(300));
}
/// Libraries of other versions.
fn sweep(but: Option<PathBuf>) {
    for f in std::fs::read_dir(protected("")).into_iter().flatten().flatten().map(|f| f.path()) {
        let ours = f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("nova-dark-")) && f.extension().is_some_and(|e| e == "dll");
        if ours && Some(&f) != but.as_ref() {
            gone(f);
        }
    }
}

// The helper.

struct Loader {
    library: HMODULE,
    hook: HOOKPROC,
    windows: String,
    /// Threads it is in already.
    done: Vec<(u32, u32)>,
    /// Programs that are none of ours, and since when that is known: a number is used again after its program has ended.
    seen: HashMap<u32, Instant>,
    /// Our hooks, and since when. Once the library is in, it does without.
    hooks: Vec<(HHOOK, Instant)>,
}
thread_local! { static LOADER: RefCell<Option<Loader>> = const { RefCell::new(None) }; }

pub fn watch() {
    unsafe {
        // One is enough, and it is there for as long as the bar.
        let Some(bar) = win::owner().and_then(|p| OpenProcess(PROCESS_SYNCHRONIZE, false, p).ok()) else { return };
        let Ok(_one) = CreateMutexW(None, false, w!("Local\\NovaDark")) else { return };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let Ok(library) = LoadLibraryExW(&HSTRING::from(library().as_os_str()), None, LOAD_LIBRARY_FLAGS(0)) else { return };
        let Some(hook) = GetProcAddress(library, s!("NovaDark")) else { return };
        let windows = std::env::var("SystemRoot").unwrap_or_default();
        LOADER.set(Some(Loader { library, hook: std::mem::transmute::<_, HOOKPROC>(hook), windows, done: vec![], seen: HashMap::new(), hooks: vec![] }));
        let _ = EnumWindows(Some(there), LPARAM(0));
        for e in [EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW] {
            SetWinEventHook(e, e, None, Some(new), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        // Holds almost nothing in memory while it waits.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        while MsgWaitForMultipleObjects(Some(&[bar]), false, let_go(), QS_ALLINPUT) != WAIT_OBJECT_0 {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
    }
}
/// Takes back hooks that have done their work. How long to wait until there is one again.
fn let_go() -> u32 {
    LOADER.with_borrow_mut(|l| {
        let Some(l) = l else { return INFINITE };
        l.hooks.retain(|(h, since)| {
            let keep = since.elapsed() < Duration::from_secs(20);
            if !keep {
                let _ = unsafe { UnhookWindowsHookEx(*h) };
            }
            keep
        });
        if l.hooks.is_empty() { INFINITE } else { 5000 }
    })
}
unsafe extern "system" fn there(h: HWND, _: LPARAM) -> BOOL {
    meet(h);
    true.into()
}
unsafe extern "system" fn new(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && !h.is_invalid() {
        meet(h);
    }
}
fn path(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(|h| Owned::new(h)) else { return String::new() };
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let _ = QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        util::text(&b)
    }
}
fn meet(h: HWND) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    LOADER.with_borrow_mut(|l| {
        let Some(l) = l else { return };
        if thread == 0 || l.done.contains(&(pid, thread)) {
            return;
        }
        let now = Instant::now();
        if l.seen.get(&pid).is_some_and(|at| now - *at < Duration::from_secs(5)) {
            return;
        }
        // A yes is never remembered: the number may be somebody else's by now.
        let path = path(pid);
        let page = || winrust_common::proc::cmdline(pid).is_some_and(|line| tools::host(&path, &l.windows, &line));
        if !(tools::listed(&path, &l.windows) || path.to_lowercase().ends_with(r"\explorer.exe") && page()) {
            if l.seen.len() > 200 {
                l.seen.clear();
            }
            l.seen.insert(pid, now);
            return;
        }
        if !wanted() {
            return;
        }
        unsafe {
            if let Ok(hook) = SetWindowsHookExW(WH_CALLWNDPROC, l.hook, Some(l.library.into()), thread) {
                l.hooks.push((hook, now));
                if l.done.len() > 200 {
                    l.done.clear();
                }
                l.done.push((pid, thread));
                // It comes in with the next message.
                let _ = SendNotifyMessageW(h, WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
    });
}
/// Only where the apps of Windows are dark, and never next to a game that looks for strangers.
fn wanted() -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    let light = util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") != Some(0);
    !light && !winrust_common::proc::list().iter().any(|(_, n)| guarded(n))
}
fn guarded(program: &str) -> bool {
    let n = program.to_lowercase();
    ["valorant", "robloxplayer", "vgc.exe", "vgtray.exe", "easyanticheat", "beservice", "eaanticheat", "faceit"].iter().any(|g| n.starts_with(g))
}

#[cfg(test)]
mod tests {
    #[test]
    fn black_or_glass() {
        let mut l = smooth_core::config::Look::default();
        assert_eq!(super::glass(&l), 0);
        l.old_tools = smooth_core::config::OldTools::Glass;
        let dark = |l: &smooth_core::config::Look| super::glass(l) >> 24;
        l.tint = 0.3;
        let clear = dark(&l);
        l.tint = 0.95;
        assert!(clear > 100 && dark(&l) > clear && dark(&l) < 256 && super::glass(&l) & 0xff_ffff == 0);
    }
    #[test]
    fn nothing_is_loaded_next_to_these() {
        for n in ["VALORANT-Win64-Shipping.exe", "vgc.exe", "RobloxPlayerBeta.exe", "EasyAntiCheat_EOS.exe", "EAAntiCheat.GameService.exe", "faceitclient.exe", "BEService.exe"] {
            assert!(super::guarded(n), "{n}");
        }
        for n in ["mmc.exe", "explorer.exe", "Discord.exe", "nova-desktop.exe"] {
            assert!(!super::guarded(n), "{n}");
        }
    }
}
