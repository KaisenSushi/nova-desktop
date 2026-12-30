//! The shell of Windows in permanent mode: a small process that starts the bar and the desktop and waits for them.
//! It runs from a copy that only an administrator can change. As long as all goes well it does nothing at all; if the bar
//! does not come up or ends in a way it should not, or if somebody holds left Shift and left Ctrl while signing in,
//! everything is undone and Explorer takes over (`permanent.rs`).
use crate::{guard, install, intercept, parts, permanent, win};
use smooth_core::i18n::tr;
use smooth_platform::{shell, util};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LCONTROL, VK_LSHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// To try all of this on a desktop of its own, next to the one in use: nothing of Windows is touched then, and nothing
/// else is started or ended. Never in a program that is given to anybody.
const DRY: bool = cfg!(feature = "dry");

/// Windows starts its shell again when it ends, whatever that is by then; but not when it ends with this. (Explorer does
/// the same when it is told to go.)
const DONE: i32 = 1;

/// How long the bar may take to come up. Right after the computer was switched on everything is slow.
const PATIENCE: Duration = Duration::from_secs(60);
/// The keys that undo it all count for this long.
const KEYS: Duration = Duration::from_secs(6);
/// After an update another copy takes over, which first waits for the one before to end.
const HANDOVER: Duration = Duration::from_secs(100);
/// How often it is looked whether the bar still answers, and how many times it may not.
const LOOK: Duration = Duration::from_secs(30);
const SILENT: u32 = 4;

/// Ends with the process at the top, whatever way that goes, and is there after it.
pub const GUARD: &str = "--guard-shell";
pub const WATCH: &str = "--watch-shell";

struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
impl Process {
    fn start(exe: &Path, args: &[&str]) -> Option<Self> {
        use std::os::windows::io::IntoRawHandle;
        let p = Command::new(exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().ok()?;
        Some(Self(HANDLE(p.into_raw_handle() as _)))
    }
    fn open(pid: u32) -> Option<Self> {
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) }.ok().map(Self)
    }
    /// What it ended with, if it has ended.
    fn ended(&self) -> Option<u32> {
        let mut code = 0;
        unsafe {
            if WaitForSingleObject(self.0, 0) != WAIT_OBJECT_0 {
                return None;
            }
            let _ = GetExitCodeProcess(self.0, &mut code);
        }
        Some(code)
    }
    fn end(&self) {
        unsafe {
            let _ = TerminateProcess(self.0, 1);
            WaitForSingleObject(self.0, 3000);
        }
    }
}

/// What we have started.
#[derive(Default)]
struct Held {
    bar: Option<Process>,
    desk: Option<Process>,
    host: Option<Process>,
}
impl Held {
    fn end(&mut self) {
        for p in [self.bar.take(), self.desk.take(), self.host.take()].into_iter().flatten() {
            p.end();
        }
    }
}

/// Not more than `most` times in `time`.
struct Tries {
    at: Vec<Instant>,
    most: usize,
    time: Duration,
}
impl Tries {
    fn new(most: usize, time: Duration) -> Self {
        Self { at: vec![], most, time }
    }
    fn again(&mut self, now: Instant) -> bool {
        self.at.retain(|t| now - *t < self.time);
        self.at.push(now);
        self.at.len() <= self.most
    }
}

fn held() -> bool {
    [VK_LSHIFT, VK_LCONTROL].into_iter().all(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}
fn note(what: &str) {
    use std::io::Write;
    let f = util::data_dir().join("shell.log");
    // The one of this sign-in and what came before, but never much.
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 64 * 1024) {
        let _ = std::fs::remove_file(&f);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(f, "{} {what}", util::local_now());
    }
}

/// Windows starts us here at every sign-in.
pub fn be() {
    // Started by hand next to a desktop that is there: nothing to do.
    let there = unsafe { GetShellWindow() };
    if !there.is_invalid() || !shell::claim() {
        std::process::exit(DONE);
    }
    let _ = std::fs::create_dir_all(util::data_dir());
    note("start");
    last(0x100);
    if !DRY {
        guard::spawn(GUARD, std::process::id());
    }
    let mut held = Held::default();
    let why = loop {
        let why = run(&mut held);
        if why != Why::Over {
            break why;
        }
        // Windows ends us too, a moment later. Unless somebody has thought better of it, and wants to save a file first.
        let mut quiet = 0;
        while quiet < 10 {
            std::thread::sleep(Duration::from_secs(1));
            quiet = if ending() { 0 } else { quiet + 1 };
        }
        note("the session goes on");
        held.end();
    };
    note(&format!("back to Explorer: {why:?}"));
    back(why, held);
    std::process::exit(DONE);
}
/// When Windows ends the session it ends us after all ordinary programs, which are at 0x280: one of them may still stop it.
pub fn last(level: u32) {
    let _ = unsafe { SetProcessShutdownParameters(level, 0) };
}
/// Somebody may end us in the Task Manager, and then Windows starts no shell again. This one waits for that.
pub fn watch(pid: u32) {
    last(0x100);
    if let Some(p) = Process::open(pid) {
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
        unsafe { WaitForSingleObject(p.0, INFINITE) };
    }
    std::thread::sleep(Duration::from_secs(5));
    // Windows has started another one, the session is over, or all is undone already.
    if ending() || shell::there() || !permanent::chosen() || !shell::claim() {
        return;
    }
    note("the shell was ended");
    back(Why::Ended(1), Held::default());
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    Keys,
    /// There is no program to run any more.
    Missing,
    /// It has not come up in time.
    Slow,
    /// It has ended with this.
    Ended(u32),
    Desktop,
    /// The session ends. Nothing is undone.
    Over,
}

/// Returns only when it must not go on.
fn run(held_by_us: &mut Held) -> Why {
    if held() {
        return Why::Keys;
    }
    let Some(exe) = (if DRY { std::env::current_exe().ok() } else { permanent::program() }) else { return Why::Missing };
    shell::hide_minimised();
    let Held { bar, desk, host } = held_by_us;
    *host = store_apps();
    // A clean exit following replacement of the installed binary is an
    // update. Count repeated exits of the same binary against the retry limit.
    let revision = || {
        let file = std::fs::metadata(&exe).ok()?;
        Some((file.modified().ok()?, file.len()))
    };
    let mut running = revision();
    let desktop = || Process::start(&exe, &[parts::FILES, "--desktop"]);
    (*desk, *bar) = (desktop(), Process::start(&exe, &[]));
    if desk.is_none() || bar.is_none() {
        return Why::Missing;
    }
    // From here on: whoever looks for viruses may have held up the two.
    let began = Instant::now();
    // The keys count from the moment the desktop can be seen: until then Windows tells nobody about them.
    let mut told: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if told.is_none_or(|t| t.elapsed() < KEYS) && held() {
            return Why::Keys;
        }
        let up = win::up();
        if told.is_none() && (up || desk_there() || began.elapsed() > Duration::from_secs(5)) {
            told = Some(Instant::now());
            shell::ready();
        }
        if up {
            break;
        }
        // It may give way to a copy that is quicker, but one must be there in the end.
        if let Some(code) = bar.as_ref().and_then(Process::ended).filter(|c| *c != 0) {
            return if over(code) { Why::Over } else { Why::Ended(code) };
        }
        if began.elapsed() > PATIENCE {
            return Why::Slow;
        }
    }
    note(&format!("up after {} ms", began.elapsed().as_millis()));
    if let Some(me) = std::env::current_exe().ok().filter(|_| !DRY) {
        let _ = Command::new(me).arg(crate::autostart::FLAG).creation_flags(DETACHED_PROCESS.0).spawn();
    }
    while told.is_some_and(|t| t.elapsed() < KEYS) {
        std::thread::sleep(Duration::from_millis(50));
        if held() {
            return Why::Keys;
        }
    }
    // Holds almost nothing in memory while it waits.
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    let minute = Duration::from_secs(60);
    let (mut bars, mut desks, mut hosts) = (Tries::new(3, minute * 10), Tries::new(3, minute), Tries::new(5, minute * 10));
    let mut silent = 0;
    loop {
        let all: Vec<HANDLE> = [bar.as_ref(), desk.as_ref(), host.as_ref()].into_iter().flatten().map(|p| p.0).collect();
        let which = unsafe { WaitForMultipleObjects(&all, false, LOOK.as_millis() as u32) };
        match which.0 {
            0 => {
                let code = bar.as_ref().and_then(Process::ended).unwrap_or(0);
                if code != 0 && over(code) {
                    return Why::Over;
                }
                // A crash is no reason to give up at once. Whoever ends the bar by hand wants Explorer.
                let crashed = code == guard::PANIC || code >= 0xC000_0000;
                if code != 0 && !crashed {
                    return Why::Ended(code);
                }
                // It was asked to end: for an update, or because Windows ends the session.
                let successor = if crashed { None } else { next(HANDOVER) };
                let current = revision();
                let updated = running.is_some() && current.is_some() && current != running;
                running = current;
                if crashed {
                    note(&format!("the bar has crashed ({code:#x}) and is started again"));
                }
                *bar = match successor {
                    Some(p) => Some(p),
                    None if over(0) => return Why::Over,
                    None if !updated && !bars.again(Instant::now()) => return Why::Ended(code),
                    None => Process::start(&exe, &[]),
                };
                if bar.is_none() {
                    return Why::Missing;
                }
                silent = 0;
            }
            1 => {
                if over(desk.as_ref().and_then(Process::ended).unwrap_or(0)) {
                    return Why::Over;
                }
                if !desks.again(Instant::now()) {
                    return Why::Desktop;
                }
                note("the desktop has ended and is started again");
                *desk = desktop();
                if desk.is_none() {
                    return Why::Missing;
                }
            }
            2 => *host = if hosts.again(Instant::now()) { store_apps() } else { None },
            _ if which == WAIT_TIMEOUT => {
                if host.is_none() && hosts.again(Instant::now()) {
                    *host = store_apps();
                }
                silent = if win::up() { 0 } else { silent + 1 };
                if silent >= SILENT {
                    silent = 0;
                    note("the bar does not answer and is started again");
                    if let Some(p) = bar.take() {
                        p.end();
                    }
                    if !bars.again(Instant::now()) {
                        return Why::Slow;
                    }
                    *bar = Process::start(&exe, &[]);
                    if bar.is_none() {
                        return Why::Missing;
                    }
                }
            }
            _ => std::thread::sleep(Duration::from_secs(1)), // never seen; not in circles, whatever it is
        }
    }
}
/// The bar that takes over from the one that has just ended.
fn next(time: Duration) -> Option<Process> {
    let since = Instant::now();
    while since.elapsed() < time {
        // One that is there but never gets anywhere is not it: the old file takes its place again (`update.rs`).
        if let Some(p) = win::owner().filter(|_| win::up()).and_then(Process::open) {
            return Some(p);
        }
        // Nobody is on the way: the new version is started by the old file, which is there for as long.
        // While the corners of all windows are changed, the program that asked for it is the next bar (`corners.rs`).
        let coming = |(pid, name): &(u32, String)| {
            let name = name.to_lowercase();
            name.starts_with("nova-desktop") && (name.ends_with(".old.exe") || winrust_common::proc::cmdline(*pid).is_some_and(|c| c.contains(&format!("{} ", crate::corners::FLAG))))
        };
        if since.elapsed() > Duration::from_secs(4) && !winrust_common::proc::list().iter().any(coming) {
            return win::owner().and_then(Process::open);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}
/// Is Windows ending the session, and our programs with it? It ends us too, a moment later.
fn over(code: u32) -> bool {
    const BY_WINDOWS: [u32; 3] = [0x4001_0004, 0xC000_013A, 0xC000_026B];
    if BY_WINDOWS.contains(&code) || ending() {
        return true;
    }
    std::thread::sleep(Duration::from_secs(2));
    ending()
}
pub fn ending() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}
fn desk_there() -> bool {
    use windows::core::w;
    unsafe { FindWindowW(w!("Progman"), w!("nova-desktop-window")).is_ok_and(|h| IsWindowVisible(h).as_bool()) }
}

/// Settings and the apps of the Store live in a part of Windows that Explorer brings along. There is one without Explorer.
fn store_apps() -> Option<Process> {
    let exe = Path::new(&std::env::var_os("SystemRoot")?).join(r"System32\ShellAppRuntime.exe");
    if DRY || !exe.is_file() {
        return None;
    }
    // It would start the programs of the sign-in too.
    winrust_common::settings::suppress_runtime_run();
    Process::start(&exe, &[])
}

/// Undo everything, in the order that counts, and have Explorer take over.
fn back(why: Why, mut held: Held) {
    if DRY {
        return held.end();
    }
    let clean = permanent::back();
    note(if clean { "undone" } else { "undone for this user; the rest needs an administrator" });
    // All of them have ended before Explorer looks: beside another desktop it is only a file manager.
    held.end();
    for (pid, name) in winrust_common::proc::list() {
        let name = name.to_lowercase();
        if pid == std::process::id() || !(name.starts_with("nova-desktop") || name == "shellappruntime.exe") {
            continue;
        }
        // The windows of the file manager may be copying something.
        let folders = winrust_common::proc::cmdline(pid).is_some_and(|c| c.contains(parts::FILES) && !c.contains("--desktop") && !c.contains("--on-desktop"));
        if let Some(p) = Process::open(pid).filter(|_| !folders) {
            p.end();
        }
    }
    shell::release();
    // Only now, and with the rights Windows gave us at the sign-in: Explorer with fewer opens neither Start nor Settings.
    let explorer = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("explorer.exe");
    let start = || {
        let p = if clean { Process::start(&explorer, &[]) } else { None };
        if p.is_none() {
            intercept::real("");
        }
        p
    };
    let there = || (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        guard::shell_is_there()
    });
    let first = start();
    if !there() {
        note("Explorer has not become the desktop and is started again");
        if let Some(p) = first {
            p.end();
        }
        start();
        there();
    }
    if why == Why::Keys {
        return;
    }
    smooth_core::i18n::set_language(util::system_look().language);
    let text = tr("Nova Desktop did not work as the desktop of Windows, so Windows Explorer is back. Permanent mode is off.");
    let _ = unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(smooth_core::APP), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

/// Nova is being removed while it is the desktop: all is undone already, and Explorer takes over.
pub fn hand_back() {
    for (pid, name) in winrust_common::proc::list() {
        if name.eq_ignore_ascii_case("nova-shell.exe") {
            if let Some(p) = Process::open(pid) {
                p.end();
            }
        }
    }
    back(Why::Keys, Held::default());
}

/// Is this the copy that Windows starts as its shell?
pub fn is_me() -> bool {
    std::env::current_exe().is_ok_and(|e| e == install::protected("nova-shell.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn not_in_circles() {
        let (mut t, now) = (Tries::new(2, Duration::from_secs(60)), Instant::now());
        assert!(t.again(now) && t.again(now) && !t.again(now));
        assert!(t.again(now + Duration::from_secs(61)));
    }
    #[test]
    fn a_program_and_what_it_ends_with() {
        let p = Process::start(Path::new(r"C:\Windows\System32\cmd.exe"), &["/c", "exit 7"]).unwrap();
        unsafe { WaitForSingleObject(p.0, 5000) };
        assert_eq!(p.ended(), Some(7));
        assert!(over(0x4001_0004) && !is_me());
    }
}
