//! Everything written outside the data folder: starting with Windows and the installed copy.
//! All of it belongs to the current user and can be undone.
use crate::win::{call, Call};
use smooth_core::i18n::tr;
use smooth_core::APP;
use smooth_platform::{apps, task, taskbar, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{w, Error, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = windows::core::Result<()>;

/// Where the entry was before there was a task, and still is where tasks are not allowed.
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Nova Desktop";

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

pub fn autostart() -> bool {
    task::on(APP) || listed()
}
fn listed() -> bool {
    let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, APP).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
    !off && util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some()
}
pub fn set_autostart(on: bool) -> Done {
    if on {
        start_with_windows(&exe().to_string_lossy())
    } else {
        unlist();
        task::remove(APP)
    }
}
fn unlist() {
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    util::reg_delete(HKEY_CURRENT_USER, RUN, APP);
}
pub fn start_with_windows(path: &str) -> Done {
    if task::add(APP, path).is_ok() {
        unlist();
        return Ok(());
    }
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &format!("\"{path}\""))
}
/// An entry from before becomes a task, for the same file.
pub fn hurry_autostart() {
    if !listed() {
        return;
    }
    if let Some(line) = util::reg_text(HKEY_CURRENT_USER, RUN, APP) {
        let _ = start_with_windows(line.trim().trim_matches('"'));
    }
}

// The helper for keys over programs that run as administrator. It has their rights, so its file lies where
// only an administrator can change it.

const KEYS: &str = "Nova keys";
/// A file that only an administrator can change.
pub fn protected(name: &str) -> PathBuf {
    folder("ProgramFiles", "Nova Desktop").join(name)
}
fn keys_file() -> PathBuf {
    protected("nova-keys.exe")
}
/// Put a program where another one may be running: that one steps aside.
pub fn put(from: &Path, to: &Path) -> Done {
    let same = || Some(std::fs::read(from).ok()? == std::fs::read(to).ok()?);
    if same() == Some(true) {
        return Ok(());
    }
    // The one before that may be running still, under the first of these names.
    let free = |f: &PathBuf| std::fs::remove_file(f).is_ok() || !f.exists();
    let old = std::iter::once("old.exe".to_string()).chain((2..12).map(|n| format!("old{n}.exe"))).map(|e| to.with_extension(e)).find(free);
    if to.exists() && std::fs::remove_file(to).is_err() {
        std::fs::rename(to, old.unwrap_or_else(|| to.with_extension("old.exe"))).map_err(wrong)?;
    }
    std::fs::copy(from, to).map(drop).map_err(wrong)
}
/// The helper, where there is one, is of this version from now on.
pub fn keys_renew() {
    if keys_file().exists() {
        let _ = keys_install();
    }
}
/// Start it, where it has been set up.
pub fn keys_run() {
    if keys_file().exists() {
        util::thread("keys above", || {
            let _ = task::run(KEYS);
        });
    }
}
/// Both of these need an administrator.
pub fn keys_install() -> Done {
    let to = keys_file();
    keys_end();
    std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(wrong)?;
    std::fs::copy(exe(), &to).map_err(wrong)?;
    task::add_high(KEYS, &to.to_string_lossy(), "--keys")?;
    task::run(KEYS)
}
pub fn keys_remove() -> Done {
    keys_end();
    crate::permanent::give_taskmgr();
    task::remove(KEYS)?;
    crate::dark::remove();
    let to = keys_file();
    if to.exists() {
        std::fs::remove_file(&to).map_err(wrong)?;
    }
    crate::permanent::clean();
    let _ = std::fs::remove_dir(to.parent().unwrap_or(&to));
    Ok(())
}
pub(crate) fn keys_end() {
    let _ = Command::new("taskkill.exe").args(["/F", "/IM", "nova-keys.exe"]).creation_flags(CREATE_NO_WINDOW.0).status();
    std::thread::sleep(Duration::from_millis(300));
}

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
fn home() -> PathBuf {
    folder("LOCALAPPDATA", r"Programs\Nova Desktop")
}
fn shortcut() -> PathBuf {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Nova Desktop.lnk")
}

/// Copy this program to the user's programs, with a shortcut and an entry in Installed apps, and start it from there.
pub fn install() -> Done {
    let to = put_in_place()?;
    if exe() != to {
        Command::new(&to).spawn().map_err(wrong)?;
    }
    Ok(())
}
/// All of it in one go and without a word, for a script or a version of Windows that comes with us.
pub fn setup() -> crate::permanent::Outcome {
    use crate::permanent::{user, Outcome, ON};
    if !winrust_common::proc::elevated() {
        return crate::permanent::ask_with("--setup");
    }
    let Some(sid) = user() else { return Outcome::Account };
    // Windows itself is nobody whose desktop this could be.
    if !sid.starts_with("S-1-5-21-") && !sid.starts_with("S-1-12-") {
        return Outcome::Account;
    }
    let Ok(to) = put_in_place() else { return Outcome::Failed };
    // The installed copy does the rest, so that it is the one Windows knows.
    Command::new(to).args([ON, &sid]).creation_flags(CREATE_NO_WINDOW.0).status().ok().and_then(|s| s.code()).map_or(Outcome::Failed, |c| Outcome::from(c as u32))
}
fn put_in_place() -> std::result::Result<PathBuf, Error> {
    // Shortcuts are written by a COM object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let (from, to) = (exe(), home().join("nova-desktop.exe"));
    if from != to {
        std::fs::create_dir_all(home()).map_err(wrong)?;
        // First the file, then the bar: in permanent mode the desktop keeps the file open, and the bar comes back by itself.
        put(&from, &to)?;
        if let Some(pid) = call(Call::Quit) {
            crate::guard::ended(pid, Duration::from_secs(6));
        }
    }
    let path = to.to_string_lossy();
    apps::write_link(&shortcut(), &path, "", tr("A shell for Windows 11"))?;
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    for (k, v) in [
        ("DisplayName", APP),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", "Nova Desktop contributors"),
        ("DisplayIcon", &path),
        ("InstallLocation", &home().to_string_lossy()),
        ("UninstallString", &format!("\"{path}\" --uninstall")),
    ] {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    for (k, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    if from != to {
        // From now on Windows starts the installed copy, not the downloaded one.
        if autostart() {
            start_with_windows(&path)?;
        }
    }
    Ok(to.clone())
}

/// Another version runs from the same file now: Installed apps should say so.
pub fn updated() {
    if exe() == home().join("nova-desktop.exe") && util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion").is_some() {
        let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    }
}

/// Undo all of it. Settings and lists are deleted only when the user says so.
pub fn uninstall() -> Done {
    let ask = |text: &str, kind| unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), kind | MB_SETFOREGROUND) };
    if ask(tr("Remove Nova Desktop from this computer?"), MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    let to = home().join("nova-desktop.exe");
    // The shell first: it would start again what is ended here, and Explorer has to be there before it goes.
    let shell = smooth_platform::shell::there();
    if crate::permanent::taken() {
        let done = crate::permanent::ask(false);
        if done != crate::permanent::Outcome::Done {
            return Err(wrong(done.text()));
        }
    }
    if shell {
        crate::wrapper::hand_back();
    }
    if !crate::corners::give_back() {
        return Err(wrong(tr("The corners of all apps could not be given back to Windows. Nova Desktop was not removed.")));
    }
    call(Call::Quit);
    std::thread::sleep(Duration::from_millis(1500));
    crate::parts::give_folders();
    taskbar::restore();
    set_autostart(false)?;
    if keys_file().exists() || crate::dark::there_for_anyone() || crate::permanent::wrapper().exists() {
        util::run(&exe().to_string_lossy(), "--keys-remove", true);
        // Our own file may be about to go.
        std::thread::sleep(Duration::from_secs(2));
    }
    crate::dark::forget();
    let _ = std::fs::remove_file(shortcut());
    util::reg_delete_tree(HKEY_CURRENT_USER, REMOVE);
    // A folder chosen by a variable may hold more than our files.
    let ours = std::env::var_os("NOVA_HOME").is_none() && util::data_dir().exists();
    if ours && ask(tr("Delete your settings, notes and lists too?"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
        let _ = std::fs::remove_dir_all(util::data_dir());
    } else if ours {
        smooth_core::store::forget(&util::data_dir());
    }
    ask(tr("Nova Desktop has been removed."), MB_OK | MB_ICONINFORMATION);
    for e in ["old.exe", "new.exe"] {
        let _ = std::fs::remove_file(to.with_extension(e));
    }
    if exe() == to {
        // A running program cannot delete itself, so a command does it a moment later:
        // this one file, and its folder if nothing else is in it.
        let line = format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", to.display(), home().display());
        Command::new("cmd.exe").raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(wrong)?;
    } else {
        let _ = std::fs::remove_file(&to);
        let _ = std::fs::remove_dir(home());
    }
    Ok(())
}

pub fn failed(e: &Error) {
    if std::env::var_os("NOVA_TEST").is_some() {
        return eprintln!("{e}");
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(e.message()), w!("Nova Desktop"), MB_OK | MB_ICONERROR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two updates while the desktop goes on with the version before both.
    #[test]
    fn a_program_that_runs_steps_aside_more_than_once() {
        let d = std::env::temp_dir().join(format!("nova-put-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (to, next) = (d.join("p.exe"), d.join("next.exe"));
        std::fs::copy(std::env::var("SystemRoot").unwrap() + r"\System32\ping.exe", &to).unwrap();
        let mut running = vec![];
        for n in 0..3u8 {
            running.push(Command::new(&to).args(["-n", "30", "127.0.0.1"]).creation_flags(CREATE_NO_WINDOW.0).stdout(std::process::Stdio::null()).spawn().unwrap());
            let mut b = std::fs::read(std::env::var("SystemRoot").unwrap() + r"\System32\ping.exe").unwrap();
            b.push(n);
            std::fs::write(&next, &b).unwrap();
            put(&next, &to).unwrap();
            assert_eq!(std::fs::read(&to).unwrap(), b);
        }
        for mut p in running {
            let _ = p.kill();
            let _ = p.wait();
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
