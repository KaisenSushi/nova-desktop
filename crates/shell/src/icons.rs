//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_core::tile::Tile;
use smooth_platform::image::Pixels;
use smooth_platform::util::data_dir;
use smooth_platform::{apps, image, wins};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::sync::RwLock;

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// What the icons of apps are put on.
static TILE: RwLock<Option<Tile>> = RwLock::new(None);
/// Returns whether that is another one than before: then all of them have to be loaded again.
pub fn set_tile(t: Option<Tile>) -> bool {
    std::mem::replace(&mut *TILE.write().unwrap(), t) != t
}
/// Is this key an app, and not a file or a picture?
pub fn is_app(key: &str) -> bool {
    let (dir, ext) = (key.contains(":\\"), Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()));
    let other = ["preview:", BIG, "wall:", FACE, "tray:"].iter().any(|p| key.starts_with(p));
    !key.is_empty() && !other && (!dir || ext.is_some_and(|e| ["exe", "lnk", "msc", "url", "appref-ms"].contains(&e.as_str())))
}

/// Slow; runs on a worker thread. The icon of an app comes on its tile. `window`: see `plain`.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    let p = plain(key, window)?;
    let tile = *TILE.read().unwrap();
    let dressed = tile.filter(|_| is_app(key)).and_then(|t| t.dress(p.w as usize, p.h as usize, &p.bgra));
    Some(dressed.map_or(p, |(n, bgra)| Pixels { w: n as u32, h: n as u32, bgra }))
}
/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
fn plain(key: &str, window: Option<isize>) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe" && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| app(key))
}
fn app(key: &str) -> Option<Pixels> {
    let size = SIZE.load(Relaxed);
    if key == crate::parts::ID {
        return crate::parts::icon(size);
    }
    let file = kept(key, size);
    if fresh(&file) {
        if let Some(p) = std::fs::read(&file).ok().and_then(unpack) {
            return Some(p);
        }
    }
    let p = apps::icon(key, size).or_else(|| apps::sender_icon(key))?;
    // Not for everything ever shown: apps, and programs by their path.
    let _ = std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(&file, pack(&p)));
    Some(p)
}

/// Icons that were loaded before. An app may get another one with an update, hence only for some days.
const DAYS: u64 = 7;
fn folder() -> PathBuf {
    data_dir().join("icons")
}
fn kept(key: &str, size: i32) -> PathBuf {
    let sum = key.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    // Those of the Store were kept on a square once, and can differ on something light.
    let kind = match key.contains('!') {
        true if apps::LIGHT.load(Relaxed) => "-light",
        true => "-bare",
        false => "",
    };
    folder().join(format!("{sum:016x}-{size}{kind}"))
}
fn age(file: &Path) -> Option<u64> {
    Some(file.metadata().ok()?.modified().ok()?.elapsed().ok()?.as_secs() / 86_400)
}
fn fresh(file: &Path) -> bool {
    age(file).is_some_and(|d| d < DAYS)
}
fn pack(p: &Pixels) -> Vec<u8> {
    [&p.w.to_le_bytes()[..], &p.h.to_le_bytes(), &p.bgra].concat()
}
/// `None` for a file that was not written to its end.
fn unpack(mut b: Vec<u8>) -> Option<Pixels> {
    let n = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (w, h) = (n(0)?, n(4)?);
    if w == 0 || h == 0 || b.len() as u64 != 8 + w as u64 * h as u64 * 4 {
        return None;
    }
    b.drain(..8);
    Some(Pixels { w, h, bgra: b })
}
/// Have it on the disk. Returns whether that was any work.
pub fn keep(key: &str) -> bool {
    !fresh(&kept(key, SIZE.load(Relaxed))) && load(key, None).is_some()
}
/// Forget those that nobody has asked for in a long time.
pub fn sweep() {
    for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        if age(&f.path()).is_some_and(|d| d > DAYS * 4) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_apps_get_a_tile() {
        for a in ["Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", r"C:\Program Files\Some\app.exe", "Chrome", r"C:\Users\me\Game.url"] {
            assert!(is_app(a), "{a}");
        }
        for f in ["", r"C:\Windows\win.ini", r"C:\me\own.png", "tray:3", r"preview:C:\a.exe", "face:x", r"big:C:\a.exe"] {
            assert!(!is_app(f), "{f}");
        }
    }
    #[test]
    fn a_kept_icon_is_the_same() {
        let p = Pixels { w: 2, h: 1, bgra: vec![1, 2, 3, 4, 5, 6, 7, 8] };
        let b = pack(&p);
        let q = unpack(b.clone()).unwrap();
        assert!(q.w == 2 && q.h == 1 && q.bgra == p.bgra);
        assert!(unpack(b[..b.len() - 1].to_vec()).is_none());
        assert!(unpack(vec![]).is_none());
    }
}
