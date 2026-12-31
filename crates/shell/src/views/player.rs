//! What is playing, large: the cover, and everything one does with a song.
use super::bar::volume_glyph;
use super::home::transport_keys;
use super::radius;
use crate::state::*;
use crate::ui::*;
use smooth_core::date::countdown;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::media::{Cmd, Repeat};

const W: f32 = 340.0;
/// Everything below the cover, and how far the title reaches into it.
const BELOW: f32 = 178.0;
const INTO: f32 = 26.0;
const SIDE: f32 = 22.0;
/// From this many pixels on a cover can fill the panel.
const SHARP: u32 = 240;

pub fn size(ctx: Ctx) -> (f32, f32) {
    // On a low screen the cover gives way, never the buttons.
    (W, (W + BELOW).min((ctx.h - 90.0).max(BELOW + 80.0)))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let all = ui.p.area();
    // Only a colour of the cover: the accent is black or white by default and would make it grey.
    let tint = st.cover.as_ref().and_then(|k| k.2).filter(|_| st.cfg.look.album_colour);
    let round = radius(st, &What::Player, all);
    let base = smooth_core::color::rgb(if c.dark { 0x0B0B0D } else { 0xF6F6F8 });
    let ground = tint.map_or(base, |t| base.mix(t, 0.16));
    ui.p.fill(all, round, ground);
    let mut a = all;
    let cover = a.cut_top(all.h - BELOW);
    match &st.cover {
        Some(k) => {
            // Browsers often hand out a tiny one. Large it is only a blur, so it is that, with the sharp one on it.
            let small = k.0.w.min(k.0.h) < SHARP;
            ui.p.image(&k.1, cover, round, if small { 0.4 } else { 1.0 });
            // Its lower half goes over into the ground, corners included.
            let fade = rect(cover.x, cover.y + cover.h * 0.45, cover.w, cover.h * 0.55);
            ui.p.fill_gradient(fade, 0.0, &[(0.0, ground.alpha(0.0)), (0.75, ground.alpha(0.92)), (1.0, ground)], false);
            if small {
                // In its own shape: those of videos are wide.
                let (w, h) = (k.0.w as f32, k.0.h as f32);
                let f = ((cover.w - 2.0 * SIDE) / w).min((cover.h - INTO - 16.0).min(190.0) / h);
                ui.p.image(&k.1, rect(cover.x, cover.y, cover.w, cover.h - INTO).center(w * f, h * f), 14.0, 1.0);
            }
        }
        None => {
            let s = (cover.h - 2.0 * INTO).min(96.0);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(s, s));
        }
    }
    ui.spot(rect(cover.x, cover.y, cover.w, cover.h - INTO - 4.0), tr("Open the player"), round, Act::OpenPlayer).glow = None;
    if t.sources > 1 {
        let b = rect(cover.right() - 46.0, cover.y + 14.0, 32.0, 32.0);
        ui.p.circle(b.cx(), b.cy(), 16.0, ground.alpha(0.72));
        ui.icon_button(b, g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }

    let mut a = rect(all.x + SIDE, cover.bottom() - INTO, all.w - 2.0 * SIDE, BELOW + INTO);
    ui.text(&t.title, a.cut_top(27.0), 19.0, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, a.cut_top(20.0), 13.5, 400, c.dim);
    a.cut_top(12.0);
    let line = a.cut_top(14.0);
    let mut times = a.cut_top(16.0);
    if t.duration > 0.0 {
        let now = t.now();
        let v = (now / t.duration) as f32;
        bar(ui, line, v, t.can_seek.then_some((tr("Position"), Slide::Seek)));
        ui.text(&countdown(now as i64), times.cut_left(70.0), 11.5, 400, c.dim);
        ui.right(&format!("-{}", countdown((t.duration - now).max(0.0) as i64)), times.cut_right(70.0), 11.5, 400, c.dim);
    }
    a.cut_top(6.0);
    let keys = a.cut_top(44.0);
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    let ends = [keys.center(keys.w + 12.0, 32.0).cut_left(32.0), keys.center(keys.w + 12.0, 32.0).cut_right(32.0)];
    if let Some(on) = t.shuffle {
        mode(ui, ends[0], g::SHUFFLE, tr("Shuffle"), on, Cmd::Shuffle(!on));
    }
    if let Some(r) = t.repeat {
        let (glyph, label) = match r {
            Repeat::Off => (g::REPEAT, tr("Repeat")),
            Repeat::All => (g::REPEAT, tr("Repeat everything")),
            Repeat::One => (g::REPEAT_ONE, tr("Repeat this song")),
        };
        mode(ui, ends[1], glyph, label, r != Repeat::Off, Cmd::Repeat(r.next()));
    }
    a.cut_top(12.0);
    let mut sound = a.cut_top(32.0);
    let device = sound.cut_right(32.0).offset(6.0, 0.0);
    let glyph = sound.cut_left(32.0).offset(-8.0, 0.0);
    ui.icon_button(device, g::HEADPHONES, tr("Sound output"), Act::Open(What::Quick(Quick::Sound)));
    ui.sign(volume_glyph(st), glyph, 16.0, c.dim);
    let v = if st.sound.muted { 0.0 } else { st.sound.volume };
    bar(ui, rect(sound.x, sound.cy() - 7.0, sound.w - 4.0, 14.0), v, Some((tr("Volume"), Slide::Volume)));
}

/// A thin line that is full as far as `v`, and can be moved if it is a slider.
fn bar(ui: &mut Ui, r: Rect, v: f32, slide: Option<(&str, Slide)>) {
    let (v, c) = (v.clamp(0.0, 1.0), ui.c);
    let line = rect(r.x, r.cy() - 2.0, r.w, 4.0);
    ui.p.fill(line, 2.0, c.track);
    ui.p.fill(rect(line.x, line.y, (line.w * v).max(4.0), 4.0), 2.0, c.text);
    if let Some((label, slide)) = slide {
        ui.p.circle(line.x + line.w * v, line.cy(), 5.0, c.text);
        let s = ui.spot(r, label, 0.0, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

/// On or off, told by its colour and a dot under it.
fn mode(ui: &mut Ui, r: Rect, glyph: char, label: &str, on: bool, cmd: Cmd) {
    let c = ui.c;
    ui.sign(glyph, r, 15.0, if on { c.text } else { c.dim.alpha(0.6) });
    if on {
        ui.p.circle(r.cx(), r.bottom() - 3.0, 1.75, c.text);
    }
    let s = ui.spot(r, label, 16.0, Act::Media(cmd));
    s.role = Role::Toggle(on);
    s.tip = Some(label.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_screen_takes_from_the_cover_only() {
        let ctx = |h| Ctx { w: 1920.0, h, monitor: 1, apps: 1 };
        assert_eq!(size(ctx(1080.0)), (W, W + BELOW));
        assert_eq!(size(ctx(500.0)), (W, 410.0));
        assert!(size(ctx(200.0)).1 > BELOW);
    }

    #[test]
    fn a_click_goes_through_all_kinds_of_repeating() {
        assert_eq!([Repeat::Off, Repeat::All, Repeat::One].map(Repeat::next), [Repeat::All, Repeat::One, Repeat::Off]);
    }
}
