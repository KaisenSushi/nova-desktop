//! rust-explorer: Nova's own icons in place of those of Windows for folders, drives, the bin and the places of the user.
//! They are known by their number in the picture list of Windows, so whatever has another picture keeps it.
use crate::*;
use std::{collections::HashMap, sync::OnceLock};
use windows_sys::Win32::Graphics::Gdi::HDC;
use winrust_common::glyph;

static KNOWN: OnceLock<HashMap<i32, char>> = OnceLock::new();

/// Asks Windows for the numbers, once. `ui::read_ahead` begins with it before there is a window, so nobody waits for long.
pub(crate) fn learn() -> &'static HashMap<i32, char> {
    KNOWN.get_or_init(|| {
        let mut all = HashMap::new();
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos};
        for (id, c) in [(FOLDERID_Desktop, '\u{E7F4}'), (FOLDERID_Downloads, '\u{E896}'), (FOLDERID_Documents, '\u{E8A5}'), (FOLDERID_Pictures, '\u{E8B9}'), (FOLDERID_Music, '\u{E8D6}'), (FOLDERID_Videos, '\u{E714}')] {
            if let Some(p) = crate::sh::known_dir(&id) { all.insert(ui::own_icon(&w(&p.to_string_lossy())), c); }
        }
        // the drive of Windows has a picture of its own there
        all.insert(ui::own_icon(&w(&format!("{}\\", env::var("SystemDrive").unwrap_or("C:".into())))), '\u{EDA2}');
        for (name, c) in [("20D04FE0-3AEA-1069-A2D8-08002B30309D", '\u{E7F4}'), ("F02C1A0D-BE21-4350-88B0-7367FC96EF3C", '\u{E968}'), ("26EE0668-A00A-44D7-9371-BEB064C98683", '\u{EC7A}'), ("59031A47-3F72-44A7-89C5-5595FE6B30EE", '\u{E77B}')] {
            all.insert(ui::nav_icons::place_icon(&format!("::{{{name}}}")), c);
        }
        for (id, c) in [(SIID_DRIVEFIXED, '\u{EDA2}'), (SIID_DRIVEREMOVE, '\u{EDA2}'), (SIID_DRIVECD, '\u{EDA2}'), (SIID_DRIVENET, '\u{E8CE}'), (SIID_SERVERSHARE, '\u{E8CE}'), (SIID_DESKTOPPC, '\u{E7F4}'), (SIID_RECYCLER, '\u{E74D}'), (SIID_RECYCLERFULL, '\u{E74D}'), (SIID_FOLDER, '\u{E8B7}')] {
            all.insert(ui::stock_icon(id), c);
        }
        // last: a place without a picture of its own looks like any other folder
        all.insert(navigate::general_icon("x", true), '\u{E8B7}');
        all.remove(&-1);
        all.remove(&0); // the blank page, which stands for "nothing found"
        all
    })
}
/// The icon for a picture of Windows' list.
pub(crate) fn of(icon: i32) -> Option<char> { learn().get(&icon).copied() }

/// The colours of the icon: on the desktop they are as white as the names there.
fn inks() -> (u32, u32) {
    if desk() { (0x00FF_FFFF, 0x00FF_FFFF) } else { (ui::pal().text, ui::pal().accent) }
}
/// Draws picture `icon` of the list `himl` as Nova has it.
pub(crate) unsafe fn draw(himl: isize, icon: i32, dc: HDC, x: i32, y: i32) {
    let (mut cx, mut cy) = (0, 0);
    if let Some(c) = of(icon).filter(|_| ImageList_GetIconSize(himl as _, &mut cx, &mut cy) != 0) {
        let (ink, accent) = inks();
        if glyph::sign_on(dc, c, cx, (x as f32 + cx as f32 / 2.0, y as f32 + cy as f32 / 2.0), ink, accent) { return; }
    }
    ImageList_Draw(himl as _, icon, dc, x, y, ILD_TRANSPARENT);
}
/// Premultiplied pixels of the icon, `px` by `px`. On the desktop it has a shadow: the wallpaper, or a light fence, may be
/// as white as the icon.
pub(crate) unsafe fn pixels(c: char, px: i32) -> Option<Box<[u32]>> {
    let (ink, accent) = inks();
    let mut out = glyph::sign_pixels(c, px, ink, accent)?;
    if desk() { shade(&mut out, px); }
    Some(out)
}
/// Puts a soft black rim under white premultiplied pixels.
fn shade(out: &mut [u32], px: i32) {
    let far = (px / 24).max(1);
    let alpha: Vec<u32> = out.iter().map(|p| p >> 24).collect();
    let at = |x: i32, y: i32| if (0..px).contains(&x) && (0..px).contains(&y) { alpha[(y * px + x) as usize] } else { 0 };
    for y in 0..px {
        for x in 0..px {
            let around: u32 = (-far..=far).flat_map(|j| (-far..=far).map(move |i| (i, j))).map(|(i, j)| at(x + i, y + j)).sum();
            let rim = (around * 2 / ((2 * far + 1) * (2 * far + 1)) as u32).min(150);
            let p = &mut out[(y * px + x) as usize];
            let a = *p >> 24;
            *p = (*p & 0x00FF_FFFF) | (a + rim * (255 - a) / 255) << 24;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_an_icon_of_nova_and_a_program_keeps_its_own() {
        let _com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let t = std::time::Instant::now();
        learn();
        println!("learned in {:?}", t.elapsed());
        assert_eq!(of(navigate::general_icon("x", true)), Some('\u{E8B7}'));
        assert_eq!(of(ui::stock_icon(SIID_RECYCLER)), Some('\u{E74D}'));
        for name in ["x.txt", "x.exe", "x.zip", "x"] { assert_eq!(of(navigate::general_icon(name, false)), None, "{name}"); }
        let p = unsafe { pixels('\u{E8B7}', 48) }.unwrap();
        assert!(p[0] == 0 && p.iter().any(|p| p >> 24 == 255));
        let mut q = vec![0u32; 25];
        q[12] = 0xFFFF_FFFF;
        shade(&mut q, 5);
        assert!(q[12] == 0xFFFF_FFFF && q[6] >> 24 > 0 && q[6] & 0xFF_FFFF == 0 && q[0] == 0, "{q:X?}");
    }
}
