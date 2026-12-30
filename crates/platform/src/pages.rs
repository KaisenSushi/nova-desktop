//! Everything in the settings of Windows, from the list it keeps for its own search.
use crate::util;
use smooth_core::pages::{finish, read, Kept, Page};
use smooth_core::store;
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Win32::UI::Shell::SHLoadIndirectString;

fn files() -> Vec<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"ImmersiveControlPanel\Settings");
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
    v.retain(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("AllSystemSettings_")));
    v.sort();
    v
}
/// The text a reference stands for.
fn name(r: &str) -> Option<String> {
    let mut b = [0u16; 4096];
    unsafe { SHLoadIndirectString(&HSTRING::from(r), &mut b, None).ok()? };
    Some(util::text(&b))
}

/// Asking for all the names takes a second, so they are kept in `cache` until Windows changes them. Empty where Windows has no
/// such list.
pub fn all(cache: &Path) -> Vec<Page> {
    let files = files();
    let about = files.iter().filter_map(|f| f.metadata().ok().map(|m| format!("{:?}{}{:?}", f.file_name(), m.len(), m.modified().ok())));
    let stamp = format!("2 {} {}", util::system_look().language, about.collect::<String>());
    let kept: Kept = store::load(cache);
    if kept.stamp == stamp {
        return kept.pages;
    }
    // Windows has several of them for its own trials. The addresses are not in all.
    let best = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).max_by_key(|t| t.matches("<PolicyIds>").count());
    let kept = Kept { stamp, pages: finish(best.map(|t| read(&t)).unwrap_or_default(), name) };
    let _ = store::save(cache, &kept);
    kept.pages
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "reads the list of this Windows: cargo test -p smooth-platform --release -- --ignored settings_list --nocapture"]
    fn settings_list_of_this_windows() {
        let at = std::env::temp_dir().join("nova-pages-test.json");
        let _ = std::fs::remove_file(&at);
        let t = std::time::Instant::now();
        let mut v = super::all(&at);
        println!("{} pages in {:?}", v.len(), t.elapsed());
        let t = std::time::Instant::now();
        assert_eq!(super::all(&at), v);
        println!("again in {:?}, {} KB", t.elapsed(), at.metadata().unwrap().len() / 1024);
        smooth_core::pages::prepare(&mut v);
        for q in ["b", "di", "mouse", "dark mode", "blue light", "vpn", "default browser", "printer", "firewall", "wallpaper", "zzzzz"] {
            let t = std::time::Instant::now();
            let r = smooth_core::pages::find(&v, q, 3, |_| 0);
            println!("{q}: {:?} {:?}", t.elapsed(), r.iter().map(|x| format!("{} [{}] {}", x.1.title, x.1.link, x.0)).collect::<Vec<_>>());
        }
        assert!(v.len() > 300);
        let _ = std::fs::remove_file(&at);
    }
}
