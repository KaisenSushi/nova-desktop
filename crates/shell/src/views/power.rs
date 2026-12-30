//! The power screen: the whole screen, for those who want it. It is off as it comes; then the same is in a menu.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const TILE: f32 = 132.0;
const GAP: f32 = 16.0;

/// All there is to choose, for the menu as well.
pub fn choices() -> Vec<(char, &'static str, Session)> {
    let mut v = vec![
        (g::LOCK, tr("Lock"), Session::Lock),
        (g::MOON, tr("Sleep"), Session::Sleep),
        (g::SIGN_OUT, tr("Sign out"), Session::SignOut),
        (g::RESTART, tr("Restart"), Session::Restart),
        (g::POWER, tr("Shut down"), Session::ShutDown),
    ];
    if smooth_platform::util::session::has_firmware() {
        v.push((g::CPU, tr("Restart to BIOS"), Session::Firmware));
    }
    v
}

pub fn draw(ui: &mut Ui) {
    let (a, c) = (ui.p.area(), ui.c);
    let all = choices();
    // In one row, or in more of them on a small screen.
    let cols = (((a.w - 80.0 + GAP) / (TILE + GAP)) as usize).clamp(1, all.len());
    let rows = all.len().div_ceil(cols);
    let high = rows as f32 * (TILE + GAP) - GAP;
    let top = a.cy() - high / 2.0 + 30.0;
    logo(ui.p, rect(a.cx() - 48.0, top - 140.0, 96.0, 68.0), c.text);
    for (i, (glyph, name, what)) in all.iter().enumerate() {
        let in_row = cols.min(all.len() - i / cols * cols);
        let left = a.cx() - (in_row as f32 * (TILE + GAP) - GAP) / 2.0;
        let r = rect((left + (i % cols) as f32 * (TILE + GAP)).round(), (top + (i / cols) as f32 * (TILE + GAP)).round(), TILE, TILE);
        ui.p.fill(r, 20.0, c.card);
        ui.spot(r, name, 20.0, Act::Session(*what));
        ui.p.icon(*glyph, rect(r.x, r.y + 26.0, r.w, 48.0), 40.0, c.text);
        ui.center(name, rect(r.x + 4.0, r.y + 90.0, r.w - 8.0, 22.0), 13.5, 500, c.text);
    }
    let back = rect(a.cx() - 80.0, top + high + 36.0, 160.0, 36.0);
    ui.spot(back, tr("Go back"), 12.0, Act::Close);
    ui.center(tr("Esc to go back"), back, 13.0, 400, c.dim);
}
