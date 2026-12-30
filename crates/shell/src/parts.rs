//! The file manager. It is in this program, but runs in a process of its own, only while its window is open: closed it
//! costs nothing, and what happens to it does not happen to the bar.
//! What Windows is told about it holds only while we run, so without us Explorer is simply back.
use smooth_core::color::Color;
use smooth_core::config::Config;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_platform::apps::{self, App};
use smooth_platform::image::Pixels;
use smooth_core::tasks::EXPLORER;
use smooth_platform::{util, wins};
use windows::core::HSTRING;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use winrust_common::{home, launch, Lang};

pub const FILES: &str = "--nova-files";
/// The name Windows and the bar know its windows by. It is kept in the settings when it is pinned.
pub const ID: &str = "NovaDesktop.Files";

/// Whether the window is one of its own. Windows does not tell others the name a program gives itself.
pub fn window(hwnd: isize, exe: &str) -> bool {
    static ME: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    // One that was open during an update runs from the file of the version before.
    if !exe.eq_ignore_ascii_case(&ME) && crate::update::plain(exe) != ME.to_lowercase() {
        return false;
    }
    wins::class_of(hwnd) == "NovaExplorer" // the others are the bar's own
}
/// Whether Windows has Explorer in its list of apps. Its name, its picture and its place on the bar are the ones people know.
pub fn explorer_there(apps: &[App]) -> bool {
    apps.iter().any(|a| a.id == EXPLORER)
}
/// For the list of apps.
pub fn app() -> App {
    App { id: ID.into(), name: tr("Files").into(), target: String::new(), place: String::new(), remove: Remove::No }
}
pub fn icon(px: i32) -> Option<Pixels> {
    let light = u8::from(look().light) as i32;
    apps::resource_icon(&std::env::current_exe().ok()?.to_string_lossy(), 120 + light, px)
}

/// Be the file manager until it ends.
pub fn be() {
    launch::set_mode(FILES);
    home::set(util::data_dir().join("apps"));
    home::set_look(look);
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(ID)) };
    rust_explorer::run();
}

/// The same colours and the same language as the bar.
fn look() -> home::Look {
    let (cfg, sys) = (Config::load(&util::data_dir().join("config.toml")), util::system_look());
    let wall = std::fs::read_to_string(util::data_dir().join(ACCENT)).ok().and_then(|t| Color::parse(t.trim()));
    winrust_common::motion::set_own(cfg.look.style != smooth_core::config::MotionStyle::None);
    let p = cfg.look.palette((sys.dark, sys.accent), wall.unwrap_or(smooth_core::color::rgb(0x7aa2f7)));
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    let bgr = |c: Color| byte(c.r) | byte(c.g) << 8 | byte(c.b) << 16;
    home::Look {
        light: !p.dark,
        colors: [bgr(p.solid), bgr(p.line), u32::MAX, u32::MAX, bgr(p.accent), bgr(p.text), bgr(p.dim)],
        glass: sys.transparency && cfg.look.glass != smooth_core::config::Glass::Solid,
        liquid: cfg.look.glass == smooth_core::config::Glass::Liquid,
        tint: cfg.look.tint,
        lang: Lang::parse(smooth_core::i18n::resolve(&cfg.general.language, sys.language)),
    }
}

/// The colour of the wallpaper, which only the bar looks for. The windows take it from here.
const ACCENT: &str = "accent.txt";
/// `used`: some of what they show has this colour.
pub fn share_accent(c: Color, used: bool) {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (file, text) = (util::data_dir().join(ACCENT), format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b)));
    if std::fs::read_to_string(&file).ok().as_deref() != Some(&text) && std::fs::write(&file, text).is_ok() && used {
        restyle();
    }
}

/// Tell the open ones that the colours or the language are others now.
pub fn restyle() {
    use windows_core::w;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), RegisterWindowMessageW(w!("NovaStyleChanged")), WPARAM(0), LPARAM(0));
    }
}

/// Where Windows looks for what opens a folder, for this user.
const FOLDERS: [&str; 3] = [r"Software\Classes\Directory\shell\open", r"Software\Classes\Folder\shell\open", r"Software\Classes\Drive\shell\open"];

/// Folders, and shortcuts to them, open in our file manager: from the desktop and from other programs.
/// Somebody else's file manager keeps what it has.
pub fn take_folders() {
    let Ok(exe) = std::env::current_exe() else { return };
    for k in FOLDERS {
        take(k, &format!("\"{}\" {FILES} \"%1\"", exe.display()));
    }
}
/// Folders are Explorer's again. In permanent mode they are ours for good.
pub fn give_folders() {
    if crate::permanent::chosen() {
        return;
    }
    FOLDERS.into_iter().for_each(give);
}
/// `None`: nobody has said anything there.
pub fn ours(root: HKEY, key: &str) -> Option<bool> {
    let command = util::reg_text(root, &format!(r"{key}\command"), "");
    if command.is_none() && util::reg_keys(root, key).is_empty() {
        return None;
    }
    Some(command.is_some_and(|c| c.contains(&format!("\" {FILES} \""))))
}
fn take(key: &str, line: &str) {
    if ours(HKEY_CURRENT_USER, key) == Some(false) {
        return;
    }
    let command = format!(r"{key}\command");
    // Without the empty DelegateExecute Windows would go on asking Explorer.
    let done = util::reg_volatile(HKEY_CURRENT_USER, key, "command")
        .and_then(|_| util::reg_set_text(HKEY_CURRENT_USER, &command, "DelegateExecute", ""))
        .and_then(|_| util::reg_set_text(HKEY_CURRENT_USER, &command, "", line));
    if done.is_err() {
        util::reg_delete_tree(HKEY_CURRENT_USER, key);
    }
}
fn give(key: &str) {
    if ours(HKEY_CURRENT_USER, key) == Some(true) {
        util::reg_delete_tree(HKEY_CURRENT_USER, key);
    }
}

fn start(args: &str) -> bool {
    std::env::current_exe().is_ok_and(|exe| util::run(&exe.to_string_lossy(), args, false))
}
/// Ours, or else the one of Windows.
pub fn open(own: bool) {
    if !(own && start(FILES)) {
        util::run("explorer.exe", "", false);
    }
}
fn desk_hosts() -> Vec<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetPropW};
    use windows_core::w;
    let (mut all, mut h) = (vec![], None);
    unsafe {
        while let Ok(next) = FindWindowExW(None, h, w!("NovaDeskHost"), None) {
            h = Some(next);
            if GetPropW(next, w!("NovaGivenUp")).is_invalid() {
                all.push(next); // one that did not answer once is not asked again
            }
        }
    }
    all
}
fn give_up(h: windows::Win32::Foundation::HWND) {
    use windows::Win32::{Foundation::HANDLE, UI::WindowsAndMessaging::SetPropW};
    let _ = unsafe { SetPropW(h, windows_core::w!("NovaGivenUp"), Some(HANDLE(1 as _))) };
}
/// Gets the menu of the desktop ready, so that the first click does not wait for a process to start. One that an earlier
/// bar left behind may be of another version: it goes.
pub fn desktop_soon() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        desk_hosts().into_iter().for_each(give_up);
        util::thread("desktop", || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            on_desktop(0, 0, 0);
        });
    });
}
/// The menu of the desktop (0 only gets it ready, 1 at a point, 2 for the menu key) pasting there (3), a look into the
/// selected file (4) or the end of it (5), done by the file manager, in a process that stays.
pub fn on_desktop(what: usize, x: i32, y: i32) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    use std::time::Duration;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows_core::w;
    static STARTED: AtomicU64 = AtomicU64::new(0);
    fn begin(what: usize, x: i32, y: i32) {
        STARTED.store(unsafe { GetTickCount64() }, Relaxed);
        start(&format!("{FILES} --on-desktop {what} {x} {y}"));
    }
    let coming = || unsafe { GetTickCount64() }.saturating_sub(STARTED.load(Relaxed)) < 3000;
    let host = desk_hosts().first().map(|h| h.0 as usize);
    if what == 0 {
        if host.is_none() && !coming() {
            begin(0, 0, 0);
        }
        return;
    }
    // Whoever had the last input may let another program come forward. Its menu has to, or it would not close.
    unsafe {
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let ask = move |h: usize| unsafe {
        let h = HWND(h as _);
        let _ = RemovePropW(h, w!("NovaTaken"));
        let at = (y as u16 as u32) << 16 | x as u16 as u32;
        PostMessageW(Some(h), RegisterWindowMessageW(w!("NovaOnDesktop")), WPARAM(what), LPARAM(at as isize)).is_ok()
    };
    // At once where there is one, not only when a thread has started.
    let asked = host.filter(|&h| ask(h));
    let coming = coming();
    util::thread("desktop", move || {
        let nap = || std::thread::sleep(Duration::from_millis(20));
        let mut asked = asked;
        // It has been started and has no window yet: a second one would only be slower.
        for _ in 0..if coming { 150 } else { 0 } {
            if asked.is_some() {
                break;
            }
            asked = desk_hosts().first().map(|h| h.0 as usize).filter(|&h| ask(h));
            nap();
        }
        if asked.is_none() && what == 5 {
            return; // nothing is open that could be closed
        }
        let Some(h) = asked else { return begin(what, x, y) };
        // It may be stuck, or busy with a question: the click is not lost, another one does it.
        let h = HWND(h as _);
        if what == 5 {
            return;
        }
        let (mut left, mut warming) = (60, 200);
        while left > 0 && warming > 0 {
            nap();
            unsafe {
                if !GetPropW(h, w!("NovaTaken")).is_invalid() {
                    return;
                }
                if GetPropW(h, w!("NovaWarming")).is_invalid() {
                    left -= 1;
                } else {
                    warming -= 1;
                }
                if !GetPropW(h, w!("NovaGivenUp")).is_invalid() {
                    return; // another click was waiting too
                }
            }
        }
        give_up(h);
        begin(what, x, y);
    });
}
/// False if it is not a folder.
pub fn folder(path: &str) -> bool {
    // An address is no path, and asking for one may take long.
    let p = std::path::Path::new(path);
    p.is_absolute() && p.is_dir() && start(&format!("{FILES} {}", launch::quoted_arg(path)))
}
pub fn reveal(path: &str) {
    if !start(&format!("{FILES} /select,\"{path}\"")) {
        util::reveal(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_come_back() {
        let key = format!(r"Software\Classes\NovaDesktop.Test{}\shell\open", std::process::id());
        let root = key.split(r"\shell").next().unwrap().to_string();
        let command = |v: &str| util::reg_text(HKEY_CURRENT_USER, &format!(r"{key}\command"), v);
        take(&key, &format!("\"C:\\a.exe\" {FILES} \"%1\""));
        assert!(command("").is_some_and(|c| c.ends_with("--nova-files \"%1\"")) && command("DelegateExecute").as_deref() == Some(""));
        give(&key);
        assert_eq!((ours(HKEY_CURRENT_USER, &key), command("")), (None, None));
        // Simulate the other application on a fresh, non-volatile class.
        util::reg_delete_tree(HKEY_CURRENT_USER, &root);
        // Another program's is left alone, both ways.
        util::reg_set_text(HKEY_CURRENT_USER, &format!(r"{key}\command"), "", "other.exe \"%1\"").unwrap();
        take(&key, "x");
        give(&key);
        assert_eq!(command("").as_deref(), Some("other.exe \"%1\""));
        util::reg_delete_tree(HKEY_CURRENT_USER, &root);
    }
}
