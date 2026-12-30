//! The corners of all windows, not only ours. Windows has no setting for them: they stand in `uDWM.dll`, and dwm-radius
//! by nohuto (https://github.com/nohuto/dwm-radius) changes them there and keeps the file of Windows next to it. It is not
//! part of Nova: it is fetched when somebody asks for it, and runs only if it is the very file that was looked at.
//!
//! It ends the part of Windows that draws the screen, which then starts anew. Our bar would lose all it shows, so it ends
//! before that and comes back after it.
use crate::permanent::{self, Outcome};
use crate::{guard, install, win};
use smooth_core::i18n::tr;
use smooth_platform::{util, web};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// Asks for the permission, and is the bar afterwards.
pub const FLAG: &str = "--corners";
/// Does it, with the rights of an administrator.
pub const SET: &str = "--corners-set";
pub const MOST: u8 = 64;

const URL: &str = "https://github.com/nohuto/dwm-radius/releases/download/V0.1.1/dwm_radius.exe";
const SUM: &str = "ce48f695c93d7db3af344b9af8bf2ecffca4455ea064d5a28d67bca0cc88c2e8";
const SIZE: usize = 163_328;

/// Where only an administrator can change it.
pub fn tool() -> PathBuf {
    install::protected("dwm_radius.exe")
}
fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("System32").join(name)
}

/// What the windows have now. `None`: as Windows made them.
pub fn now() -> Option<u8> {
    read(&system("uDWM.dll"), &system("uDWM_dwm_radius.bak"))
}
/// The tool puts the two numbers behind the last of the code, and makes the code that much longer.
fn read(file: &Path, before: &Path) -> Option<u8> {
    let size = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
    // An update of Windows brings a file of its own, and what is next to it means nothing any more.
    if size(file)? != size(before)? {
        return None;
    }
    let tail = |p: &Path| {
        let mut f = std::fs::File::open(p).ok()?;
        let mut head = [0u8; 4096];
        f.read_exact(&mut head).ok()?;
        let long = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
        let nt = long(0x3c)? as usize;
        let sections = nt + 24 + (long(nt + 20)? & 0xffff) as usize;
        if head.get(sections..sections + 6)? != b".text\0" {
            return None;
        }
        let (used, at) = (long(sections + 8)?, long(sections + 20)?);
        let mut r = [0u8; 4];
        f.seek(SeekFrom::Start(u64::from(at) + u64::from(used.checked_sub(8)?))).ok()?;
        f.read_exact(&mut r).ok()?;
        Some((long(nt + 8)?, used, f32::from_le_bytes(r)))
    };
    let ((made, used, radius), (made_before, plain, _)) = (tail(file)?, tail(before)?);
    (made == made_before && used == plain.next_multiple_of(4) + 8 && (0.0..=f32::from(MOST)).contains(&radius)).then_some(radius.round() as u8)
}

fn word(to: Option<u8>) -> String {
    to.map_or("windows".into(), |r| r.to_string())
}
fn number(word: &str) -> Option<Option<u8>> {
    if word == "windows" { Some(None) } else { word.parse().ok().filter(|r| *r <= MOST).map(Some) }
}

/// From the settings. Another program does it, because this one ends on the way.
pub fn apply(to: Option<u8>, trial: bool) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Relaxed) {
        return;
    }
    util::thread("corners", move || {
        // The question of Windows may come to the front.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).args([FLAG, &word(to)]).args(trial.then_some("--try")).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().and_then(|mut p| p.wait());
        }
        BUSY.store(false, Relaxed);
    });
}
fn line(to: &str, bar: Option<u32>) -> String {
    format!("{SET} {to} {}", bar.unwrap_or(0))
}
/// Before Nova goes: the file of Windows is back, or nobody has changed it from here.
pub fn give_back() -> bool {
    !tool().exists() || permanent::ask_with(&line("windows", win::owner())) == Outcome::Done
}
/// True if the bar has ended for it, whether or not it worked: then this program is the next one.
pub fn change(to: &str) -> bool {
    let bar = win::owner();
    let done = permanent::ask_with(&line(to, bar));
    let gone = bar.is_some_and(|pid| guard::ended(pid, Duration::ZERO));
    if !matches!(done, Outcome::Done | Outcome::Refused) {
        let say = || install::failed(&windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("The corners were not changed. This needs Windows 11 22H2 or newer, and the internet the first time.")));
        if gone { util::thread("corners", say) } else { say() }
    }
    gone
}
/// `bar` is the one that has to end first; 0 if there is none.
pub fn set(to: &str, bar: u32) -> Outcome {
    let Some(to) = number(to).filter(|_| winrust_common::proc::elevated()) else { return Outcome::Failed };
    let tool = tool();
    let run = |args: &[&str]| Command::new(&tool).args(args).creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success());
    // Whoever looks for viruses wants to see a new program first. That is better done while the bar is still there.
    if !fetched(&tool) || !run(&["-h"]) {
        return Outcome::Failed;
    }
    // Never under a bar that is still there.
    if bar != 0 && !(win::quit(bar) && guard::ended(bar, Duration::from_secs(15))) {
        return Outcome::Failed;
    }
    let ok = match to {
        None => run(&["-d"]),
        Some(r) => run(&["-r", &r.to_string()]),
    };
    drawn();
    if ok && to.is_none() {
        let _ = std::fs::remove_file(&tool);
        let _ = tool.parent().map(std::fs::remove_dir); // only if nothing else is in it
    }
    // It also complains when all is done but the screen has not started anew by itself.
    if ok || (to.is_some() && now() == to) { Outcome::Done } else { Outcome::Failed }
}
/// Waits until Windows draws the screen again. A bar that starts before that has nothing to draw on.
fn drawn() {
    let since = Instant::now();
    let mut good = 0;
    while good < 5 && since.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(200));
        let there = winrust_common::proc::list().iter().any(|(_, n)| n.eq_ignore_ascii_case("dwm.exe"));
        good = if there && unsafe { DwmFlush() }.is_ok() { good + 1 } else { 0 };
    }
}
fn right(b: &[u8]) -> bool {
    b.len() == SIZE && util::sha256(b) == SUM
}
fn fetched(tool: &Path) -> bool {
    if std::fs::read(tool).is_ok_and(|b| right(&b)) {
        return true;
    }
    let Ok(b) = web::fetch(URL, SIZE, |_| {}) else { return false };
    right(&b) && tool.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(tool, b).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// As much of a program file as is looked at.
    fn file(name: &str, used: u32, radius: f32) -> PathBuf {
        let mut b = vec![0u8; 8192];
        b[0x3c] = 0x80;
        b[0x80 + 20..0x80 + 22].copy_from_slice(&240u16.to_le_bytes());
        let s = 0x80 + 24 + 240;
        b[s..s + 5].copy_from_slice(b".text");
        b[s + 8..s + 12].copy_from_slice(&used.to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&4096u32.to_le_bytes());
        let at = 4096 + used as usize - 8;
        b[at..at + 4].copy_from_slice(&radius.to_le_bytes());
        let f = std::env::temp_dir().join(format!("nova-corners-{}-{name}", std::process::id()));
        std::fs::write(&f, b).unwrap();
        f
    }
    #[test]
    fn the_radius_in_use_is_read_from_the_file() {
        let (plain, square, round) = (file("plain", 100, 0.0), file("square", 108, 0.0), file("round", 108, 10.0));
        assert_eq!(read(&square, &plain), Some(0));
        assert_eq!(read(&round, &plain), Some(10));
        assert_eq!(read(&plain, &plain), None, "as Windows made it");
        assert_eq!(read(&round, Path::new(r"C:\none")), None);
        for f in [plain, square, round] {
            let _ = std::fs::remove_file(f);
        }
    }
    #[test]
    fn only_a_radius_the_tool_knows_gets_through() {
        for r in [None, Some(0), Some(10), Some(MOST)] {
            assert_eq!(number(&word(r)), Some(r));
        }
        for w in ["65", "-1", "", "8 -d", "windows2"] {
            assert_eq!(number(w), None, "{w}");
        }
        assert!(!right(&[0; SIZE]));
    }
}
