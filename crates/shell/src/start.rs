//! Starting programs in ways that the shell of Windows does not offer. It comes from the task manager of WinRust.
use smooth_platform::util;
use windows::core::{Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ELEVATION_REQUIRED};
use windows::Win32::System::Diagnostics::Debug::{DebugActiveProcessStop, DebugSetProcessKillOnExit};
use windows::Win32::System::Threading::*;

/// Versions before this one had Windows start us with this in place of its Task Manager.
pub const OLD_TASKMGR: &str = "--nova-taskmgr";
/// The same, asked for again with the rights that the Task Manager needs.
pub const TASKMGR: &str = "--real-taskmgr";

/// The number of the new process.
fn create(exe: Option<&str>, line: &str, how: PROCESS_CREATION_FLAGS) -> Result<u32> {
    let exe = exe.map(HSTRING::from);
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe {
        let name = exe.as_ref().map_or(PCWSTR::null(), |e| PCWSTR(e.as_ptr()));
        CreateProcessW(name, Some(PWSTR(line.as_mut_ptr())), None, None, false, how, None, None, &si, &mut pi)?;
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(pi.dwProcessId)
}

/// Starts a program although something else is set to open in its place: Windows does not look for that when the program
/// is started to be debugged. We let go of it at once.
pub fn past_ifeo(exe: &str, line: &str) -> Result<()> {
    let pid = create(Some(exe), line, DEBUG_ONLY_THIS_PROCESS)?;
    unsafe {
        let _ = DebugSetProcessKillOnExit(false); // our end must not take it down
        let _ = DebugActiveProcessStop(pid);
    }
    Ok(())
}

/// The Task Manager of Windows, for as long as a version before this one still stands in its place. It needs the rights
/// of an administrator; without `ask` nobody is asked for them again.
pub fn taskmgr(args: &str, ask: bool) {
    let exe = format!(r"{}\System32\Taskmgr.exe", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    let Err(e) = past_ifeo(&exe, format!("\"{exe}\" {args}").trim_end()) else { return };
    if ask && e.code() == ERROR_ELEVATION_REQUIRED.to_hresult() {
        if let Ok(me) = std::env::current_exe() {
            util::run(&me.to_string_lossy(), format!("{TASKMGR} {args}").trim_end(), true);
        }
    }
}

/// What stands in the list of programs for the sign-in: first as a whole line, so that the arguments stay as they are,
/// then by the shell, which knows addresses, documents and programs that are in no folder of the path.
pub fn run_line(line: &str) -> bool {
    let line = util::expand(line.trim());
    if line.is_empty() {
        return false;
    }
    create(None, &line, PROCESS_CREATION_FLAGS(0)).is_ok() || util::open(&line) || split_args(&line).is_some_and(|(file, args)| util::run(file, args, false))
}
/// The program and its arguments, when there are any.
fn split_args(line: &str) -> Option<(&str, &str)> {
    let (file, args) = match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => line.split_once(' ')?,
    };
    let args = args.trim();
    (!args.is_empty()).then_some((file, args))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_is_split_into_program_and_arguments() {
        assert_eq!(split_args("msedge https://example.com /x"), Some(("msedge", "https://example.com /x")));
        assert_eq!(split_args(r#""C:\My Apps\a.exe"  -v"#), Some((r"C:\My Apps\a.exe", "-v")));
        assert_eq!(split_args("msedge"), None);
        assert_eq!(split_args(r#""C:\My Apps\a.exe""#), None);
    }
}
