//! Permanent mode: we are the shell of Windows, and Explorer is never started. Its Task Manager stays as it is.
//!
//! Windows is told so in the registry only; no file of its own is touched. What it is told to start is a copy of this
//! program in a folder that only an administrator can change: Windows starts no shell from anywhere else, and what stands
//! in place of `explorer.exe` for the whole computer must not be open to every program. All of it is done in one go, by
//! a process that has been allowed to, and all of it is undone if one step fails.
//!
//! The way back does not need that permission again: a task holds it. And there are three ways that do not need us at all:
//! the protected rollback script, a task of Windows that looks at every sign-in whether our file is still there, and Windows itself,
//! which starts Explorer for every user who has not chosen this.
use crate::install;
use smooth_core::i18n::tr;
use smooth_platform::{task, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub const SHELL: &str = "--shell";
pub const INTERCEPT: &str = "--intercept-explorer";
pub const ON: &str = "--permanent-on";
pub const OFF: &str = "--permanent-off";

const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const WINLOGON: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
/// Where Windows looks for the name of the shell: for all users the same, or in the settings of each.
const EVERYONE: &str = r"SYS:Microsoft\Windows NT\CurrentVersion\Winlogon";
const EACH: &str = r"USR:Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
/// Ours, in the settings of the user: which program to run, and how things were before.
const OWN: &str = r"Software\Nova Desktop\Permanent";
/// What opens a folder, for this user.
const FOLDERS: [&str; 3] = ["Directory", "Folder", "Drive"];
const ROLLBACK: &str = "Nova Desktop rollback";
const RESCUE: &str = "Nova Desktop rescue";
/// Ours, for the whole computer: whose shell we are, and what the choice of the shell was before.
const MACHINE: &str = r"SOFTWARE\Nova Desktop";
const INSTALL_LOG: &str = "permanent-install.log";

fn log_install(message: &str) {
    let _ = std::fs::write(install::protected(INSTALL_LOG), message);
}

fn stage<T>(name: &str, result: Result<T>) -> Result<T> {
    result.map_err(|error| wrong(format!("{name}: {} ({:#010x})", error.message(), error.code().0 as u32)))
}

/// Which part of the registry: the real one, or a small one for tests.
struct Reg {
    machine: (HKEY, String),
    user: (HKEY, String),
}
impl Reg {
    fn real() -> Self {
        Self { machine: (HKEY_LOCAL_MACHINE, String::new()), user: (HKEY_CURRENT_USER, String::new()) }
    }
    fn ini(&self) -> String {
        format!(r"{}{NT}\IniFileMapping\system.ini\boot", self.machine.1)
    }
    fn options(&self, program: &str) -> String {
        format!(r"{}{NT}\Image File Execution Options\{program}", self.machine.1)
    }
    fn shell_of_all(&self) -> String {
        format!(r"{}{NT}\Winlogon", self.machine.1)
    }
    fn own(&self) -> String {
        format!("{}{MACHINE}", self.machine.1)
    }
    /// What the mapping was before we set it. Another shell may have needed the same.
    fn mapped_before(&self) -> Option<String> {
        util::reg_text(self.machine.0, &self.own(), "Mapping")
    }
    fn mine(&self, key: &str) -> String {
        format!("{}{key}", self.user.1)
    }
    fn folder(&self, class: &str) -> String {
        self.mine(&format!(r"Software\Classes\{class}\shell\open"))
    }
    fn debugger(&self, program: &str) -> Option<String> {
        util::reg_text(self.machine.0, &self.options(program), "Debugger")
    }
    fn mapped(&self) -> Option<String> {
        util::reg_text(self.machine.0, &self.ini(), "Shell")
    }
    fn shell(&self) -> Option<String> {
        util::reg_text(self.user.0, &self.mine(WINLOGON), "Shell")
    }
}

/// The copy that Windows starts.
pub fn wrapper() -> PathBuf {
    install::protected("nova-shell.exe")
}
fn named(line: &str) -> bool {
    line.to_lowercase().contains(r"\nova-shell.exe")
}
/// The program this user runs, as the copy above has to know it.
pub fn program() -> Option<PathBuf> {
    util::reg_text(HKEY_CURRENT_USER, OWN, "Program").map(PathBuf::from).filter(|p| p.is_file())
}
/// Is it set up for this user? It counts from the next sign-in on.
pub fn chosen() -> bool {
    let r = Reg::real();
    r.shell().is_some_and(|s| named(&s)) && r.mapped().is_some_and(|m| m.eq_ignore_ascii_case(EACH))
}
/// Is Windows told of us in any place, for whichever user?
pub fn taken() -> bool {
    left(&Reg::real())
}
/// The mapping reads the same whoever has set it. It is somebody else's if they are the shell of this user, or stand in
/// for Explorer: that place is one for all users, while the shell is chosen by each. And it stays where it was so before us.
fn mapped_by_us(r: &Reg) -> bool {
    let set = match r.mapped_before() {
        Some(before) => !before.eq_ignore_ascii_case(EACH),
        None => r.shell().is_some_and(|s| named(&s)),
    };
    set &&     r.mapped().is_some_and(|m| m.eq_ignore_ascii_case(EACH)) && r.shell().is_none_or(|s| named(&s)) && r.debugger("explorer.exe").is_none_or(|l| named(&l))
}
fn left(r: &Reg) -> bool {
    r.debugger("explorer.exe").is_some_and(|l| named(&l)) || r.debugger("taskmgr.exe").is_some_and(|l| named(&l)) || mapped_by_us(r) || r.shell().is_some_and(|s| named(&s))
}

fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

/// Versions before this one stood in for the Task Manager too: their shell for good, their helper for as long as it ran.
fn was_taskmgr(line: &str) -> bool {
    named(line) || line.ends_with(&format!("\" {}", crate::start::OLD_TASKMGR))
}
fn free_taskmgr(r: &Reg) {
    if r.debugger("taskmgr.exe").is_some_and(|l| was_taskmgr(&l)) {
        util::reg_delete(r.machine.0, &r.options("taskmgr.exe"), "Debugger");
        empty_out(r.machine.0, &r.options("taskmgr.exe"));
    }
}
/// The Task Manager is that of Windows again. It needs the rights of an administrator.
pub fn give_taskmgr() {
    free_taskmgr(&Reg::real());
}

/// Something else may already stand in one of these places. Then it belongs to somebody, and nothing is changed.
fn free(r: &Reg) -> Result<()> {
    let all = util::reg_text(r.machine.0, &r.shell_of_all(), "Shell");
    let others = |l: Option<String>, ours: fn(&str) -> bool| l.is_some_and(|l| !ours(&l));
    if !all.is_some_and(|s| s.trim().eq_ignore_ascii_case("explorer.exe"))
        || others(r.mapped(), |m| m.eq_ignore_ascii_case(EVERYONE) || m.eq_ignore_ascii_case(EACH))
        || others(r.shell(), named)
        || others(r.debugger("explorer.exe"), named)
    {
        return Err(Error::new(ERROR_ALREADY_ASSIGNED.to_hresult(), ""));
    }
    Ok(())
}
/// Only what does not need the next step to work comes before it: whenever this stops, Windows still starts.
fn take(r: &Reg, wrapper: &Path, program: &Path, autostart: bool) -> Result<()> {
    let w = wrapper.display();
    let set = |key: &str, name: &str, v: &str| util::reg_set_text(r.user.0, key, name, v);
    set(&r.mine(OWN), "Program", &program.to_string_lossy())?;
    util::reg_set_u32(r.user.0, &r.mine(OWN), "Autostart", autostart as u32)?;
    free_taskmgr(r);
    stage("Configure explorer.exe registration", util::reg_set_text(r.machine.0, &r.options("explorer.exe"), "Debugger", &format!("\"{w}\" {INTERCEPT}")))?;
    stage("Configure per-user shell", set(&r.mine(WINLOGON), "Shell", &format!("\"{w}\"")))?;
    if r.mapped_before().is_none() {
        stage("Remember shell selection", util::reg_set_text(r.machine.0, &r.own(), "Mapping", &r.mapped().unwrap_or_default()))?;
    }
    stage("Configure shell selection", util::reg_set_text(r.machine.0, &r.ini(), "Shell", EACH))?;
    for class in FOLDERS {
        let (key, kept) = (r.folder(class), r.mine(&format!(r"{OWN}\Before\{class}")));
        // What we have put there ourselves for as long as we run is nothing to keep.
        if crate::parts::ours(r.user.0, &key) == Some(true) {
            util::reg_delete_tree(r.user.0, &key);
        } else if crate::parts::ours(r.user.0, &key) == Some(false) {
            util::reg_delete_tree(r.user.0, &kept);
            copy(r.user.0, &key, &kept)?;
            util::reg_delete_tree(r.user.0, &key);
        }
        let command = format!(r"{key}\command");
        // Without the empty DelegateExecute Windows would go on asking Explorer.
        let handler = set(&command, "DelegateExecute", "")
            .and_then(|()| set(&command, "", &format!("\"{}\" {} \"%1\"", program.display(), crate::parts::FILES)));
        match handler {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_CHILD_MUST_BE_VOLATILE.to_hresult() => {
                // Older builds can leave a volatile association parent until Windows
                // restarts. Explorer interception still routes folder launches.
                util::reg_delete_tree(r.user.0, &key);
                if crate::parts::ours(r.user.0, &kept).is_some() {
                    copy(r.user.0, &kept, &key)?;
                }
            }
            Err(e) => stage(&format!("Configure {class} folder handler"), Err(e))?,
        }
    }
    let done = r.debugger("explorer.exe").is_some_and(|l| named(&l)) && r.mapped().as_deref() == Some(EACH) && r.shell().is_some_and(|s| named(&s));
    if done { Ok(()) } else { Err(wrong("Windows did not retain the shell configuration")) }
}
/// The way back, in this order: first Explorer can be started again, then Windows starts it again,
/// then folders are as they were. To start Explorer is up to the caller, and never before this. One step that fails keeps
/// none of the others from being done.
fn give(r: &Reg) -> Result<()> {
    // 1
    if r.debugger("explorer.exe").is_some_and(|l| named(&l)) {
        util::reg_delete(r.machine.0, &r.options("explorer.exe"), "Debugger");
        empty_out(r.machine.0, &r.options("explorer.exe"));
    }
    free_taskmgr(r);
    // 2
    if mapped_by_us(r) {
        let _ = util::reg_set_text(r.machine.0, &r.ini(), "Shell", EVERYONE);
    }
    if r.shell().is_some_and(|s| named(&s)) {
        util::reg_delete(r.user.0, &r.mine(WINLOGON), "Shell");
    }
    let all = r.shell_of_all();
    if !util::reg_text(r.machine.0, &all, "Shell").is_some_and(|s| !s.trim().is_empty() && !named(&s)) {
        let _ = util::reg_set_text(r.machine.0, &all, "Shell", "explorer.exe");
    }
    // 3
    if util::reg_text(r.user.0, &r.mine(OWN), "Program").is_some() {
        for class in FOLDERS {
            let (key, kept) = (r.folder(class), r.mine(&format!(r"{OWN}\Before\{class}")));
            if crate::parts::ours(r.user.0, &key) != Some(false) {
                util::reg_delete_tree(r.user.0, &key);
                if !util::reg_keys(r.user.0, &kept).is_empty() {
                    let _ = copy(r.user.0, &kept, &key);
                }
            }
        }
    }
    if left(r) { Err(wrong("")) } else { Ok(()) }
}
fn forget(r: &Reg) {
    util::reg_delete_tree(r.machine.0, &r.own());
    util::reg_delete_tree(r.user.0, &r.mine(OWN));
}
/// A key with nothing in it any more.
fn empty_out(root: HKEY, key: &str) {
    let _ = unsafe { windows::Win32::UI::Shell::SHDeleteEmptyKeyW(root, &HSTRING::from(key)) };
}
fn copy(root: HKEY, from: &str, to: &str) -> Result<()> {
    unsafe {
        let mut k = HKEY::default();
        RegCreateKeyExW(root, &HSTRING::from(to), None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut k, None).ok()?;
        let done = RegCopyTreeW(root, &HSTRING::from(from), k).ok();
        let _ = RegCloseKey(k);
        done
    }
}

/// The user this process runs for, as Windows writes it in the registry.
pub fn user() -> Option<String> {
    use windows::Win32::Security::{Authorization::ConvertSidToStringSidW, *};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let (mut b, mut n) = ([0u64; 32], 0);
        let got = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(t);
        got.ok()?;
        let mut s = windows::core::PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s).ok()?;
        let text = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        text
    }
}

/// Where the script finds things. In a test that is a small registry, and nothing is ended.
struct Places {
    nt: String,
    own: String,
    /// The settings of all users who are signed in.
    users: String,
    real: bool,
    /// Seconds until the first look, and between the ones after it.
    wait: (u32, u32),
}
impl Places {
    fn real() -> Self {
        Self { nt: format!("HKLM\\{NT}"), own: format!("HKLM\\{MACHINE}"), users: "HKU".into(), real: true, wait: (90, 10) }
    }
}

/// The same four steps for a console, without a line of ours: for when nothing else works. It is run by hand, and by a
/// task of Windows, as Windows itself (then with `/look`), whenever somebody signs in. Like `give` it changes only what
/// names us, so it does no harm when it is run once too often, or when another shell has come after us.
fn script(exe: &Path, p: &Places) -> String {
    let Places { nt, own, users, real, wait } = p;
    let exe = exe.display();
    let ping = |seconds: u32| format!("ping -n {} 127.0.0.1 >nul", seconds + 1);
    let (first, again, pause) = (ping(wait.0), ping(wait.1), ping(wait.1.min(2)));
    let ours = "findstr /i /l /c:\"nova-shell.exe\" >nul";
    let classes: String = FOLDERS
        .iter()
        .map(|c| {
            format!(
                "reg delete \"%~1\\Software\\Classes\\{c}\\shell\\open\" /f >nul 2>&1\r\n\
                 reg query \"%~1\\{OWN}\\Before\\{c}\" >nul 2>&1 && reg copy \"%~1\\{OWN}\\Before\\{c}\" \"%~1\\Software\\Classes\\{c}\\shell\\open\" /s /f >nul 2>&1\r\n"
            )
        })
        .collect();
    let rights = if *real {
        "if not defined AUTO fltmc >nul 2>&1 || (\r\n\
         \x20 echo An administrator is needed. Please confirm.\r\n\
         \x20 powershell -NoProfile -Command \"Start-Process -FilePath '%~f0' -Verb RunAs\"\r\n\
         \x20 exit /b\r\n\
         )\r\n"
    } else {
        ""
    };
    let (restart, sign_out, explorer) = if *real {
        (
            "shutdown /r /t 15 /c \"Nova Desktop did not start. Windows restarts with its own desktop.\"",
            "logoff %DEAD% >nul 2>&1",
            "taskkill /f /im nova-shell.exe >nul 2>&1\r\n\
             taskkill /f /im ShellAppRuntime.exe >nul 2>&1\r\n\
             taskkill /f /im nova-desktop.exe >nul 2>&1\r\n\
             start \"\" \"%SystemRoot%\\explorer.exe\"\r\n",
        )
    } else {
        ("echo restart", "echo sign out", "echo explorer\r\n")
    };
    format!(
        "@echo off\r\n\
         rem Nova Desktop, permanent mode: this brings Windows Explorer back.\r\n\
         rem Run it from anywhere, also from a command prompt. It changes the registry only, and there only what is ours.\r\n\
         setlocal\r\n\
         set \"PATH=%SystemRoot%\\System32;%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\"\r\n\
         set \"NT={nt}\"\r\n\
         set \"WL={WINLOGON}\"\r\n\
         set AUTO=\r\n\
         if /i not \"%~1\"==\"/look\" goto undo\r\n\
         set AUTO=1\r\n\
         rem Is the file gone, broken or kept from running? It is asked three times.\r\n\
         for /l %%i in (1,1,3) do (\"{exe}\" --version >nul 2>&1 && goto runs) & {pause}\r\n\
         goto undo\r\n\
         \r\n\
         :runs\r\n\
         rem It works. Has everybody a desktop? Only if somebody has none for a whole minute is anything done.\r\n\
         {first}\r\n\
         for /l %%i in (1,1,6) do (call :dead & if not defined DEAD exit /b) & {again}\r\n\
         call :users\r\n\
         if defined OTHERS exit /b\r\n\
         if not defined USERS exit /b\r\n\
         \r\n\
         :undo\r\n\
         {rights}\
         set OURS=\r\n\
         reg query \"%NT%\\Image File Execution Options\\explorer.exe\" /v Debugger 2>nul | {ours} && set OURS=1\r\n\
         call :users\r\n\
         if defined USERS set OURS=1\r\n\
         if defined AUTO if not defined OURS exit /b\r\n\
         \r\n\
         rem 1. Explorer can be started again, and the Task Manager, where an earlier version stood in for it\r\n\
         reg query \"%NT%\\Image File Execution Options\\explorer.exe\" /v Debugger 2>nul | {ours} && reg delete \"%NT%\\Image File Execution Options\\explorer.exe\" /v Debugger /f >nul 2>&1\r\n\
         reg query \"%NT%\\Image File Execution Options\\taskmgr.exe\" /v Debugger 2>nul | findstr /i /l /c:\"nova-shell.exe\" /c:\"--nova-taskmgr\" >nul && reg delete \"%NT%\\Image File Execution Options\\taskmgr.exe\" /v Debugger /f >nul 2>&1\r\n\
         \r\n\
         rem 2. Windows starts Explorer again, and folders open as they did before\r\n\
         for /f \"delims=\" %%K in ('reg query \"{users}\" 2^>nul') do reg query \"%%K\\%WL%\" /v Shell 2>nul | {ours} && call :user \"%%K\"\r\n\
         set KEEP=\r\n\
         if defined OTHERS set KEEP=1\r\n\
         reg query \"%NT%\\Image File Execution Options\\explorer.exe\" /v Debugger >nul 2>&1 && set KEEP=1\r\n\
         reg query \"{own}\" /v Mapping 2>nul | findstr /i /l /c:\"USR:\" >nul && set KEEP=1\r\n\
         if not defined KEEP reg add \"%NT%\\IniFileMapping\\system.ini\\boot\" /v Shell /t REG_SZ /d \"{EVERYONE}\" /f >nul\r\n\
         reg query \"%NT%\\Winlogon\" /v Shell 2>nul | findstr /i /r /c:\"nova-shell.exe\" /c:\"REG_SZ *$\" >nul && reg delete \"%NT%\\Winlogon\" /v Shell /f >nul 2>&1\r\n\
         reg query \"%NT%\\Winlogon\" /v Shell >nul 2>&1 || reg add \"%NT%\\Winlogon\" /v Shell /t REG_SZ /d explorer.exe /f >nul\r\n\
         reg delete \"{own}\" /f >nul 2>&1\r\n\
         \r\n\
         rem 3. Only now\r\n\
         if not defined AUTO goto explorer\r\n\
         rem Nobody whose desktop works loses anything: only if there is one user, and that one sees nothing, Windows restarts.\r\n\
         {again}\r\n\
         call :dead\r\n\
         if not defined DEAD exit /b\r\n\
         if defined OTHERS exit /b\r\n\
         if \"%COUNT%\"==\"1\" ({restart}) else ({sign_out})\r\n\
         exit /b\r\n\
         \r\n\
         :explorer\r\n\
         {explorer}\
         echo Windows Explorer is back. It is best to sign out once.\r\n\
         exit /b\r\n\
         \r\n\
         rem DEAD: a session of a user without any desktop. COUNT: how many sessions there are.\r\n\
         :dead\r\n\
         set DEAD=\r\n\
         set COUNT=0\r\n\
         for /f \"tokens=4 delims=,\" %%s in ('tasklist /nh /fo csv /fi \"imagename eq sihost.exe\" 2^>nul') do echo %%~s| findstr /r \"^[0-9][0-9]*$\" >nul && call :session %%~s\r\n\
         exit /b\r\n\
         :session\r\n\
         set /a COUNT+=1\r\n\
         tasklist /nh /fi \"session eq %1\" 2>nul | findstr /i /b \"nova-shell.exe explorer.exe userinit.exe\" >nul || set DEAD=%1\r\n\
         exit /b\r\n\
         \r\n\
         rem USERS: somebody has chosen us. OTHERS: somebody has chosen another shell.\r\n\
         :users\r\n\
         set USERS=\r\n\
         set OTHERS=\r\n\
         for /f \"delims=\" %%K in ('reg query \"{users}\" 2^>nul') do reg query \"%%K\\%WL%\" /v Shell >nul 2>&1 && call :choice \"%%K\"\r\n\
         exit /b\r\n\
         :choice\r\n\
         reg query \"%~1\\%WL%\" /v Shell 2>nul | {ours} && (set USERS=1& exit /b)\r\n\
         reg query \"%~1\\%WL%\" /v Shell 2>nul | findstr /i /r /c:\" explorer.exe *$\" >nul || set OTHERS=1\r\n\
         exit /b\r\n\
         \r\n\
         :user\r\n\
         reg delete \"%~1\\%WL%\" /v Shell /f >nul 2>&1\r\n\
         reg query \"%~1\\{OWN}\" /v Program >nul 2>&1 || exit /b\r\n\
         {classes}\
         reg delete \"%~1\\{OWN}\" /f >nul 2>&1\r\n\
         exit /b\r\n"
    )
}
/// Written so that only an administrator can change it: it is run with their rights.
fn guard_file(p: &Path, text: &str) -> Result<()> {
    // Nothing that somebody else may have put there, not even its rights.
    if p.exists() {
        std::fs::remove_file(p).map_err(wrong)?;
    }
    std::fs::write(p, text).map_err(wrong)?;
    let ok = Command::new(system("icacls.exe")).arg(p).args(["/inheritance:r", "/grant", "*S-1-5-18:F", "*S-1-5-32-544:F", "*S-1-5-32-545:RX"]).creation_flags(CREATE_NO_WINDOW.0).output();
    let output = ok.map_err(wrong)?;
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr);
        Err(wrong(format!("icacls exited with {}: {}", output.status, detail.trim())))
    }
}
fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(name)
}

/// What the process with the rights ends with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Done = 0,
    Failed = 1,
    /// Another program has taken one of the places.
    Other = 2,
    /// Whoever gave the permission is somebody else: this user has no right to ways back.
    Account = 3,
    /// The question of Windows was answered with no.
    Refused = 4,
    /// It is already set up for another user here.
    Taken = 5,
    /// This Windows lacks the part that shows Settings and the apps of the Store without Explorer.
    Old = 6,
}
impl From<u32> for Outcome {
    fn from(code: u32) -> Self {
        [Self::Done, Self::Other, Self::Account, Self::Refused, Self::Taken, Self::Old].into_iter().find(|o| *o as u32 == code).unwrap_or(Self::Failed)
    }
}
impl Outcome {
    pub fn text(self) -> &'static str {
        match self {
            Outcome::Done => "",
            Outcome::Failed => tr("Windows did not allow all of the changes, so all of them were taken back."),
            Outcome::Other => tr("Another program already stands in for Explorer. Nothing was changed."),
            Outcome::Account => tr("This needs an account that is itself an administrator. Nothing was changed."),
            Outcome::Refused => tr("Nothing was changed."),
            Outcome::Taken => tr("Nova Desktop is already the desktop of another user of this computer. Nothing was changed."),
            Outcome::Old => tr("This version of Windows cannot do without Explorer yet: Settings and Store apps would not open. Update Windows first. Nothing was changed."),
        }
    }
}

/// With the rights of an administrator: set all of it up, or leave everything as it was.
pub fn turn_on(sid: &str) -> Outcome {
    if !winrust_common::proc::elevated() || user().as_deref() != Some(sid) {
        return Outcome::Account;
    }
    if !system("ShellAppRuntime.exe").is_file() {
        return Outcome::Old;
    }
    let r = Reg::real();
    if someone_else(&r, sid) {
        return Outcome::Taken;
    }
    match free(&r).and_then(|()| set_up(&r, sid)) {
        Ok(()) => {
            log_install("Permanent mode configured.");
            Outcome::Done
        }
        Err(e) if e.code() == ERROR_ALREADY_ASSIGNED.to_hresult() => Outcome::Other,
        Err(e) => {
            let restored = undo(&r);
            log_install(&format!("{}
Rollback completed: {restored}", e.message()));
            Outcome::Failed
        }
    }
}
/// The places of the whole computer are there once, so one user can have them.
fn someone_else(r: &Reg, sid: &str) -> bool {
    let user = util::reg_text(r.machine.0, &r.own(), "User");
    let there = |u: &str| !util::reg_keys(r.machine.0, &format!(r"{}{NT}\ProfileList", r.machine.1)).iter().all(|k| k != u);
    r.debugger("explorer.exe").is_some_and(|l| named(&l)) && user.is_some_and(|u| u != sid && there(&u))
}
fn set_up(r: &Reg, sid: &str) -> Result<()> {
    stage("Remember the user", util::reg_set_text(r.machine.0, &r.own(), "User", sid))?;
    let (me, to) = (std::env::current_exe()?, wrapper());
    std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(wrong)?;
    stage("Copy shell executable", install::put(&me, &to))?;
    // Something that guards the computer may not let it run. Better to hear of that now than at the next sign-in.
    let fine = |n: u32| {
        std::thread::sleep(Duration::from_millis(700 * n as u64));
        crate::update::works(&to)
    };
    if !(0..3).all(fine) {
        return Err(wrong("the copy does not start"));
    }
    let text = script(&to, &Places::real());
    let kept = install::protected("rollback.bat");
    stage("Protect rollback script", guard_file(&kept, &text))?;
    stage("Register rollback task", task::add_high(ROLLBACK, &to.to_string_lossy(), OFF))?;
    let cmd = system("cmd.exe");
    stage("Register sign-in recovery task", task::add_system(RESCUE, &cmd.to_string_lossy(), &rescue(&kept)))?;
    // The helper of an earlier version may stand in for the Task Manager. Stop it before
    // that is taken back, so that it cannot do it again.
    install::keys_end();
    let autostart = install::autostart() || util::reg_u32(r.user.0, &r.mine(OWN), "Autostart") == Some(1);
    let setup = take(r, &to, &me, autostart);
    install::keys_renew();
    crate::dark::renew();
    setup?;
    if autostart {
        stage("Disable ordinary autostart", install::set_autostart(false))?;
    }
    Ok(())
}
/// At sign-in Windows invokes the protected recovery script to check the shell.
fn rescue(script: &Path) -> String {
    let s = script.display();
    format!("/d /s /c \"\"{s}\" /look\"")
}
/// With the rights of an administrator: everything as it was before.
pub fn turn_off() -> Outcome {
    if undo(&Reg::real()) { Outcome::Done } else { Outcome::Failed }
}
fn undo(r: &Reg) -> bool {
    let own = |name: &str| util::reg_u32(r.user.0, &r.mine(OWN), name);
    let (autostart, program) = (own("Autostart") == Some(1), util::reg_text(r.user.0, &r.mine(OWN), "Program"));
    let ok = give(r).is_ok();
    if let Some(p) = program.filter(|_| autostart) {
        let _ = install::start_with_windows(&p);
    }
    if ok {
        forget(r);
        let _ = task::remove(RESCUE);
        // The file of the shell stays for as long as it may be running; Windows does not start it any more.
    }
    ok
}
/// Nothing of it is left on the computer, once it is off.
pub fn clean() {
    if !taken() {
        let _ = task::remove(ROLLBACK);
        for f in ["nova-shell.exe", "nova-shell.old.exe", "rollback.bat", INSTALL_LOG] {
            let _ = std::fs::remove_file(install::protected(f));
        }
    }
}

/// Asks Windows for the permission and has it done. Waits for the answer.
pub fn ask(on: bool) -> Outcome {
    let line = if on { format!("{ON} {}", user().unwrap_or_default()) } else { OFF.to_string() };
    ask_with(&line)
}
pub fn ask_with(line: &str) -> Outcome {
    match elevated(line) {
        Ok(code) => Outcome::from(code),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Outcome::Refused,
        Err(_) => Outcome::Failed,
    }
}
fn elevated(line: &str) -> Result<u32> {
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::*;
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
    let args = HSTRING::from(line);
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: windows::core::w!("runas"),
            lpFile: windows::core::PCWSTR(exe.as_ptr()),
            lpParameters: windows::core::PCWSTR(args.as_ptr()),
            ..Default::default()
        };
        ShellExecuteExW(&mut i)?;
        let mut code = 1;
        WaitForSingleObject(i.hProcess, INFINITE);
        let _ = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        Ok(code)
    }
}
/// The way back without a question, by the task that has the permission. False if that did not work in time; then at least
/// what belongs to the user is as it was, and Windows starts Explorer for them again.
pub fn back() -> bool {
    if task::run(ROLLBACK).is_ok() {
        for _ in 0..150 {
            if !taken() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = give(&Reg::real());
    !taken()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Small(Reg, String);
    impl Small {
        /// A registry like that of a new Windows, in a corner of the real one.
        fn new(name: &str) -> Self {
            let root = format!(r"Software\NovaTest-{name}-{}", std::process::id());
            let r = Reg { machine: (HKEY_CURRENT_USER, format!(r"{root}\Machine\")), user: (HKEY_CURRENT_USER, format!(r"{root}\User\")) };
            util::reg_set_text(HKEY_CURRENT_USER, &r.ini(), "Shell", EVERYONE).unwrap();
            util::reg_set_text(HKEY_CURRENT_USER, &r.shell_of_all(), "Shell", "explorer.exe").unwrap();
            Small(r, root)
        }
        fn all(&self) -> Vec<String> {
            fn walk(k: &str, out: &mut Vec<String>) {
                for (n, _, v) in winrust_common::reg::values(&format!(r"HKCU\{k}")) {
                    out.push(format!("{k}|{n}|{v:?}"));
                }
                for s in util::reg_keys(HKEY_CURRENT_USER, k) {
                    walk(&format!(r"{k}\{s}"), out);
                }
            }
            let mut out = vec![];
            walk(&self.1, &mut out);
            out.sort();
            out
        }
    }
    impl Drop for Small {
        fn drop(&mut self) {
            util::reg_delete_tree(HKEY_CURRENT_USER, &self.1);
        }
    }
    fn files() -> (PathBuf, PathBuf) {
        (r"C:\Program Files\Nova Desktop\nova-shell.exe".into(), r"C:\Some folder\nova-desktop.exe".into())
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        let s = Small::new("back");
        let r = &s.0;
        // Another file manager opens folders here, and Windows has notes of its own on Explorer.
        let other = format!(r"{}\command", r.folder("Folder"));
        util::reg_set_text(HKEY_CURRENT_USER, &other, "", "other.exe \"%1\"").unwrap();
        util::reg_set_u32(HKEY_CURRENT_USER, &r.options("explorer.exe"), "Kept", 7).unwrap();
        let before = s.all();
        let (w, p) = files();
        free(r).unwrap();
        take(r, &w, &p, true).unwrap();
        assert!(left(r));
        assert_eq!(r.debugger("explorer.exe").as_deref(), Some(r#""C:\Program Files\Nova Desktop\nova-shell.exe" --intercept-explorer"#));
        assert_eq!(r.debugger("taskmgr.exe"), None, "the Task Manager is not touched");
        assert_eq!(r.shell().as_deref(), Some(r#""C:\Program Files\Nova Desktop\nova-shell.exe""#));
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, &r.shell_of_all(), "Shell").as_deref(), Some("explorer.exe"), "other users keep theirs");
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, &other, "").as_deref(), Some(r#""C:\Some folder\nova-desktop.exe" --nova-files "%1""#));
        // Twice is as good as once: what was there before is not forgotten for it.
        free(r).unwrap();
        take(r, &w, &p, true).unwrap();
        give(r).unwrap();
        forget(r);
        assert!(!left(r));
        assert_eq!(s.all(), before);
        // And once more when there is nothing to give back.
        give(r).unwrap();
        assert_eq!(s.all(), before);
    }
    #[test]
    fn it_can_stop_anywhere_and_go_back() {
        let s = Small::new("stop");
        let r = &s.0;
        let before = s.all();
        let (w, _) = files();
        util::reg_set_text(HKEY_CURRENT_USER, &r.own(), "Mapping", EVERYONE).unwrap();
        let before = [before, s.all()].concat().into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        // Only the first steps were done.
        util::reg_set_text(HKEY_CURRENT_USER, &r.options("explorer.exe"), "Debugger", &format!("\"{}\" {INTERCEPT}", w.display())).unwrap();
        assert!(left(r));
        give(r).unwrap();
        assert_eq!(s.all(), before);
        util::reg_set_text(HKEY_CURRENT_USER, &r.ini(), "Shell", EACH).unwrap();
        give(r).unwrap();
        assert_eq!(s.all(), before);
        // Whatever happened to the entry for everybody, it names Explorer in the end.
        util::reg_delete(HKEY_CURRENT_USER, &r.shell_of_all(), "Shell");
        give(r).unwrap();
        assert_eq!(s.all(), before);
    }
    #[test]
    fn what_belongs_to_others_is_left_alone() {
        let s = Small::new("others");
        let r = &s.0;
        for (key, name, value) in [
            (r.options("explorer.exe"), "Debugger", "x.exe"),
            (r.mine(WINLOGON), "Shell", "cairo.exe"),
            (r.shell_of_all(), "Shell", "kiosk.exe"),
            (r.ini(), "Shell", "SYS:Something\\Else"),
        ] {
            let was = util::reg_text(HKEY_CURRENT_USER, &key, name);
            util::reg_set_text(HKEY_CURRENT_USER, &key, name, value).unwrap();
            let there = s.all();
            assert_eq!(free(r).unwrap_err().code(), ERROR_ALREADY_ASSIGNED.to_hresult(), "{value}");
            give(r).unwrap();
            assert_eq!(s.all(), there, "{value}");
            match was {
                Some(v) => util::reg_set_text(HKEY_CURRENT_USER, &key, name, &v).unwrap(),
                None => util::reg_delete(HKEY_CURRENT_USER, &key, name),
            }
        }
    }
    /// Versions before this one stood in for it.
    #[test]
    fn the_task_manager_is_given_back() {
        let s = Small::new("taskmgr");
        let r = &s.0;
        let set = |line: &str| util::reg_set_text(HKEY_CURRENT_USER, &r.options("taskmgr.exe"), "Debugger", line).unwrap();
        let before = s.all();
        let (w, p) = files();
        let shell = r#""C:\Program Files\Nova Desktop\nova-shell.exe" --nova-taskmgr"#;
        for old in [shell, r#""C:\Program Files\Nova Desktop\nova-keys.exe" --nova-taskmgr"#] {
            set(old);
            free_taskmgr(r);
            assert_eq!(s.all(), before, "{old}");
            set(old);
            free(r).unwrap();
            take(r, &w, &p, false).unwrap();
            assert_eq!(r.debugger("taskmgr.exe"), None, "{old}");
            set(old);
            give(r).unwrap();
            forget(r);
            assert_eq!(s.all(), before, "{old}");
        }
        set(shell);
        assert!(left(r));
        // What another program has put there stays, and is no obstacle.
        for other in [r#""C:\Tools\procexp64.exe""#, r#""C:\Tools\other.exe" --nova-taskmgr /x"#, r#""C:\Program Files\Smooth\smooth-keys.exe" --taskmgr"#] {
            set(other);
            let there = s.all();
            free(r).unwrap();
            take(r, &w, &p, false).unwrap();
            assert_eq!(r.debugger("taskmgr.exe").as_deref(), Some(other));
            give(r).unwrap();
            forget(r);
            assert_eq!(s.all(), there, "{other}");
        }
    }
    /// Smooth Desktop, where Nova comes from, takes the same places in the same way.
    #[test]
    fn smooth_stays_the_shell() {
        let s = Small::new("smooth");
        let r = &s.0;
        let exe = r#""C:\Program Files\Smooth\smooth-shell.exe""#;
        for (key, name, value) in [
            (r.options("explorer.exe"), "Debugger", format!("{exe} --intercept-explorer")),
            (r.options("taskmgr.exe"), "Debugger", format!("{exe} --taskmgr")),
            (r.mine(WINLOGON), "Shell", exe.to_string()),
            (r.ini(), "Shell", EACH.to_string()),
            (format!(r"{}\command", r.folder("Folder")), "", r#""C:\Apps\smooth-desktop.exe" --files "%1""#.to_string()),
        ] {
            util::reg_set_text(HKEY_CURRENT_USER, &key, name, &value).unwrap();
        }
        assert_eq!(crate::parts::ours(HKEY_CURRENT_USER, &r.folder("Folder")), Some(false));
        // Chosen by this user, and then by another one: only the places of the whole computer tell of it.
        for this_user in [true, false] {
            if !this_user {
                util::reg_delete(HKEY_CURRENT_USER, &r.mine(WINLOGON), "Shell");
            }
            let there = s.all();
            assert!(!left(r) && free(r).is_err());
            give(r).unwrap();
            assert_eq!(s.all(), there);
        }
    }
    /// Another shell had the same mapping before: it keeps it.
    #[test]
    fn the_mapping_of_another_shell_stays() {
        let s = Small::new("mapping");
        let r = &s.0;
        util::reg_set_text(HKEY_CURRENT_USER, &r.ini(), "Shell", EACH).unwrap();
        assert!(!left(r), "it is not ours");
        let before = s.all();
        let (w, p) = files();
        free(r).unwrap();
        take(r, &w, &p, false).unwrap();
        give(r).unwrap();
        forget(r);
        assert_eq!(s.all(), before);
    }
    #[test]
    fn one_user_can_have_it() {
        let s = Small::new("users");
        let r = &s.0;
        let set = |k: &str, n: &str, v: &str| util::reg_set_text(HKEY_CURRENT_USER, k, n, v).unwrap();
        set(&r.own(), "User", "S-1-5-21-1");
        assert!(!someone_else(r, "S-1-5-21-2"), "nothing is set up");
        set(&r.options("explorer.exe"), "Debugger", "\"C:\\Program Files\\Nova Desktop\\nova-shell.exe\" --intercept-explorer");
        assert!(!someone_else(r, "S-1-5-21-2"), "an account that is gone");
        set(&format!(r"{}{NT}\ProfileList\S-1-5-21-1", r.machine.1), "ProfileImagePath", "x");
        assert!(someone_else(r, "S-1-5-21-2") && !someone_else(r, "S-1-5-21-1"));
    }

    /// Runs the script itself on a small registry. What it printed.
    fn run_script(s: &Small, exe: &Path, look: bool) -> String {
        let d = std::env::temp_dir().join(format!("nova rescue {} {}", std::process::id(), s.1.rsplit('\\').next().unwrap()));
        std::fs::create_dir_all(&d).unwrap();
        let bat = d.join("roll back.bat");
        let places = Places { nt: format!(r"HKCU\{}{NT}", s.0.machine.1), own: format!(r"HKCU\{}", s.0.own()), users: format!(r"HKCU\{}\Users", s.1), real: false, wait: (0, 0) };
        std::fs::write(&bat, script(exe, &places)).unwrap();
        let mut c = Command::new(system("cmd.exe"));
        if look { c.raw_arg(rescue(&bat)); } else { c.raw_arg(format!("/d /s /c \"\"{}\"\"", bat.display())); }
        let out = c.creation_flags(CREATE_NO_WINDOW.0).output().unwrap();
        let _ = std::fs::remove_dir_all(&d);
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    }
    /// A file that is not there, also where Nova is the shell of the computer that runs the tests.
    fn gone() -> &'static Path {
        Path::new(r"C:\Nova is not here\nova-shell.exe")
    }
    /// The user is one of those the script finds.
    fn small(name: &str) -> Small {
        let mut s = Small::new(name);
        s.0.user.1 = format!(r"{}\Users\S-1-5-21-7\", s.1);
        util::reg_set_text(HKEY_CURRENT_USER, &s.0.mine("Software"), "Kept", "x").unwrap();
        s
    }
    #[test]
    fn the_script_undoes_all_of_it_and_nothing_else() {
        let s = small("script");
        let r = &s.0;
        util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{}\command", r.folder("Folder")), "", "other.exe \"%1\"").unwrap();
        let before = s.all();
        let (w, p) = files();
        for look in [false, true] {
            util::reg_set_text(HKEY_CURRENT_USER, &r.own(), "User", "S-1-5-21-7").unwrap();
            take(r, &w, &p, true).unwrap();
            assert!(left(r));
            // Our file is not there, so the task of Windows does the same as the user by hand.
            let said = run_script(&s, gone(), look);
            assert!(!left(r), "{said}");
            let now: Vec<String> = s.all().into_iter().filter(|l| !l.contains("(Default)")).collect();
            assert_eq!(now, before, "{said}");
            // The one who runs these tests has a desktop, so nothing is restarted.
            assert_eq!((said.contains("explorer"), said.contains("restart")), (!look, false), "{said}");
            // Once more, as at every sign-in from now on: nothing to do, and no restart.
            let again = run_script(&s, gone(), true);
            assert!(again.trim().is_empty() && s.all().len() >= before.len(), "{again}");
        }
    }
    /// Smooth Desktop, or any other shell, may have come after us, with our task still there.
    #[test]
    fn the_script_leaves_other_shells_alone() {
        let s = small("script-other");
        let r = &s.0;
        let exe = r#""C:\Program Files\Smooth\smooth-shell.exe""#;
        for (key, name, value) in [
            (r.options("explorer.exe"), "Debugger", format!("{exe} --intercept-explorer")),
            (r.mine(WINLOGON), "Shell", exe.to_string()),
            (r.ini(), "Shell", EACH.to_string()),
        ] {
            util::reg_set_text(HKEY_CURRENT_USER, &key, name, &value).unwrap();
        }
        let before = s.all();
        for look in [false, true] {
            let said = run_script(&s, gone(), look);
            assert_eq!(s.all(), before, "{said}");
        }
        // And the other user's shell stays when ours goes.
        util::reg_set_text(HKEY_CURRENT_USER, &r.options("explorer.exe"), "Debugger", "\"C:\\Program Files\\Nova Desktop\\nova-shell.exe\" --intercept-explorer").unwrap();
        let said = run_script(&s, gone(), true);
        assert_eq!((r.debugger("explorer.exe"), r.shell().as_deref(), r.mapped().as_deref()), (None, Some(exe), Some(EACH)), "{said}");
    }
    #[test]
    fn a_file_that_works_is_left_alone() {
        let s = small("script-fine");
        let r = &s.0;
        let (w, p) = files();
        take(r, &w, &p, true).unwrap();
        let before = s.all();
        let said = run_script(&s, &system("curl.exe"), true);
        assert_eq!(s.all(), before, "{said}");
        let t = script(&w, &Places::real());
        assert!(t.is_ascii() && t.lines().all(|l| !l.contains('\n')) && t.contains("HKLM\\SOFTWARE\\Microsoft\\Windows NT") && t.contains("reg query \"HKU\""));
    }
    #[test]
    fn who_we_are() {
        assert!(user().is_some_and(|s| s.starts_with("S-1-5-")));
        assert!(!named(r"C:\Program Files\Nova Desktop\nova-keys.exe") && named(r#""C:\Program Files\Nova Desktop\Nova-Shell.exe" --x"#));
    }
}
