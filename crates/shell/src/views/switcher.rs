//! Alt+Tab: live pictures of every window, numbered, filtered by typing.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::config::Switcher;
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const HEAD: f32 = 32.0;

/// Columns and tile size for `n` windows on this screen.
fn grid(n: usize, ctx: Ctx) -> (usize, f32, f32) {
    let n = n.max(1);
    let room = (ctx.w * 0.86 - 2.0 * PAD, ctx.h * 0.74 - 2.0 * PAD);
    let tile = |cols: usize| (room.0 / cols as f32).min(330.0).min((room.1 / n.div_ceil(cols) as f32 - HEAD) * 1.6);
    // As big as possible while everything fits. Several ways to do that: rather wide than tall, and full rows.
    let most = (1..=n.min(9)).map(tile).fold(0.0, f32::max);
    let shape = |cols: usize| {
        let rows = n.div_ceil(cols);
        let wide = cols as f32 * most / (rows as f32 * (most / 1.6 + HEAD));
        (wide / 2.2).ln().abs() + 0.3 * (cols * rows - n) as f32
    };
    let cols = (1..=n.min(9)).filter(|c| tile(*c) > most - 0.5).min_by(|a, b| shape(*a).total_cmp(&shape(*b))).unwrap_or(1);
    (cols, most, most / 1.6 + HEAD)
}

/// Column and row of the `i`th of `n` windows. A last row that is not full stands in the middle.
fn cell(i: usize, n: usize, cols: usize) -> (f32, f32) {
    let row = i / cols;
    let free = cols - (n - row * cols).min(cols);
    ((i % cols) as f32 + free as f32 / 2.0, row as f32)
}

pub fn cards(st: &State) -> bool {
    st.cfg.general.switcher == Switcher::Cards
}
/// Only the icons, as small as it gets, and the name of the chosen one below.
const ICON: f32 = 76.0;
fn compact(st: &State) -> bool {
    st.cfg.general.switcher == Switcher::Compact
}
/// Columns and rows of `n` icons on this screen.
fn icons(n: usize, ctx: Ctx) -> (usize, usize) {
    let cols = (((ctx.w * 0.8 - 2.0 * PAD) / ICON) as usize).clamp(1, n.max(1));
    (cols, n.div_ceil(cols))
}
/// How large the chosen window and those behind it are, and how far their middles are from its own, as parts of its width.
const DEPTH: [(f32, f32); 3] = [(1.0, 0.0), (0.78, 0.52), (0.6, 0.92)];
const NAME: f32 = 36.0;
/// How wide the chosen one of `n` windows is, and how far the others reach to each side of its middle.
fn front(n: usize, ctx: Ctx) -> (f32, f32) {
    let (k, off) = DEPTH[(n / 2).min(2)];
    let reach = off + k / 2.0;
    let w = (ctx.w * 0.86 / 2.0 / reach).min(ctx.w * 0.25).min(ctx.h * 0.33 * 1.6).min(480.0);
    (w, w * reach)
}
/// Which windows are on show and where their pictures are, those behind others first. The list goes round, so the
/// chosen one always has neighbours on both sides.
fn deal(n: usize, selected: usize, ctx: Ctx) -> Vec<(usize, Rect)> {
    let (w, reach) = front(n, ctx);
    let (l, r) = (((n.max(1) - 1) / 2).min(2) as isize, (n / 2).min(2) as isize);
    let mut v: Vec<isize> = (-l..=r).collect();
    v.sort_by_key(|d| -d.abs());
    v.into_iter()
        .map(|d| {
            let (k, off) = DEPTH[d.unsigned_abs()];
            let at = rect(reach + d.signum() as f32 * off * w - w * k / 2.0, w / 1.6 * (1.0 - k) / 2.0, w * k, w / 1.6 * k);
            ((selected as isize + d).rem_euclid(n as isize) as usize, at)
        })
        .collect()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = st.switch.len();
    let filter = if st.draft(Field::Filter).is_empty() { 0.0 } else { 40.0 };
    if n == 0 {
        return (380.0, 130.0 + filter);
    }
    if cards(st) {
        let (w, reach) = front(n, ctx);
        return ((2.0 * (reach + PAD)).max(300.0), w / 1.6 + 14.0 + NAME + 2.0 * PAD + filter);
    }
    if compact(st) {
        let (cols, rows) = icons(n, ctx);
        return ((cols as f32 * ICON + 2.0 * PAD).max(260.0), rows as f32 * ICON + 30.0 + 2.0 * PAD + filter);
    }
    let (cols, w, h) = grid(n, ctx);
    ((cols as f32 * w + 2.0 * PAD).max(260.0), n.div_ceil(cols) as f32 * h + 2.0 * PAD + filter)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let floats = cards(st);
    if floats && st.switch.is_empty() {
        ui.p.fill(a, 16.0, c.solid);
    }
    if !st.draft(Field::Filter).is_empty() {
        let mut f = a.cut_top(34.0);
        a.cut_top(6.0);
        if floats {
            f = f.center(260.0, 34.0);
            ui.p.fill(f, 17.0, c.solid);
            f = f.inset(8.0, 0.0);
        }
        ui.p.icon(g::SEARCH, f.cut_left(28.0), 14.0, c.dim);
        ui.edit(f, Field::Filter, "", 14.0);
    }
    if st.switch.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if st.draft(Field::Filter).is_empty() { "" } else { tr("Nothing matches") });
    }
    if floats {
        return draw_cards(ui, a);
    }
    if compact(st) {
        return draw_icons(ui, a);
    }
    let (cols, w, h) = grid(st.switch.len(), ui.ctx);
    let left = a.cx() - cols as f32 * w / 2.0;
    for (i, hwnd) in st.switch.iter().enumerate() {
        let Some(win) = st.wins.iter().find(|x| x.hwnd == *hwnd) else { continue };
        let id = st.owner.get(hwnd).cloned().unwrap_or_default();
        let (x, y) = cell(i, st.switch.len(), cols);
        let r = rect(left + x * w, a.y + y * h, w, h).inset(4.0, 4.0);
        let on = i == st.selected;
        if on {
            ui.out.ring = Some((r, 16.0));
        }
        let s = ui.spot(r, &win.title, 16.0, Act::Window(*hwnd));
        s.role = Role::Radio(on);
        s.glow = None;
        let mut t = rect(r.x + 10.0, (r.y + 5.0).round(), r.w - 14.0, 22.0);
        ui.picture(&IconRef::App(id.clone()), t.cut_left(18.0).center(17.0, 17.0));
        t.cut_left(7.0);
        // On a small tile the name needs the room; Delete closes there too.
        if r.w >= 120.0 {
            // As tall as the number beside it, and on the same line: digits stand a little below the middle.
            // On whole pixels, so that the highlight has the cross in its middle.
            let x = t.cut_right(22.0);
            let x = rect(x.x.round(), x.y + 1.0, 22.0, 22.0);
            ui.p.cross(x.cx(), x.cy(), 3.6, 1.1, c.dim);
            ui.spot(x, &format!("{} {}", tr("Close"), win.title), 11.0, Act::CloseWindow(*hwnd));
        }
        if i < 9 {
            ui.center(&(i + 1).to_string(), t.cut_right(14.0), 11.0, 600, c.faint);
        }
        ui.text(&win.title, t, 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        let shot = rect(r.x + 7.0, r.y + 30.0, r.w - 14.0, r.h - 37.0);
        if win.minimized {
            // The window manager keeps the last picture of it, which covers this. One that was never open has none.
            ui.picture(&IconRef::App(id), shot.center(48.0, 48.0));
        }
        ui.out.thumbs.push((*hwnd, shot));
    }
}

fn draw_icons(ui: &mut Ui, mut a: Rect) {
    let (st, c, n) = (ui.st, ui.c, ui.st.switch.len());
    let name = a.cut_bottom(26.0);
    let (cols, _) = icons(n, ui.ctx);
    let left = a.cx() - cols as f32 * ICON / 2.0;
    for (i, hwnd) in st.switch.iter().enumerate() {
        let Some(win) = st.wins.iter().find(|x| x.hwnd == *hwnd) else { continue };
        let id = st.owner.get(hwnd).cloned().unwrap_or_default();
        let (x, y) = cell(i, n, cols);
        let r = rect(left + x * ICON, a.y + y * ICON, ICON, ICON).inset(3.0, 3.0);
        let on = i == st.selected;
        if on {
            ui.out.ring = Some((r, 16.0));
            ui.center(&win.title, name, 13.0, 600, c.text);
        }
        let s = ui.spot(r, &win.title, 16.0, Act::Window(*hwnd));
        s.role = Role::Radio(on);
        s.glow = None;
        ui.picture(&IconRef::App(id), r.center(48.0, 48.0));
    }
}

/// Nothing but the windows themselves, and the name of the one in front.
fn draw_cards(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let left = a.cx() - front(st.switch.len(), ui.ctx).1;
    for (i, at) in deal(st.switch.len(), st.selected, ui.ctx) {
        let hwnd = st.switch[i];
        let Some(win) = st.wins.iter().find(|x| x.hwnd == hwnd) else { continue };
        let id = st.owner.get(&hwnd).cloned().unwrap_or_default();
        let shot = at.offset(left, a.y);
        let on = i == st.selected;
        let s = ui.spot(shot, &win.title, 9.0, Act::Window(hwnd));
        s.role = Role::Radio(on);
        s.glow = None;
        if st.blank.contains(&hwnd) {
            ui.p.fill(shot, 9.0, c.solid);
            ui.picture(&IconRef::App(id.clone()), shot.center(48.0, 48.0));
        }
        ui.out.thumbs.push((hwnd, shot));
        if on {
            let wide = ui.p.measure(&win.title, 13.0, 600).ceil().min((shot.w - 60.0).max(120.0));
            let name = rect((shot.cx() - wide / 2.0 - 25.0).round(), (shot.bottom() + 14.0).round(), wide + 52.0, NAME);
            ui.p.fill(name, NAME / 2.0, c.solid);
            let mut t = name.inset(13.0, 0.0);
            ui.picture(&IconRef::App(id), t.cut_left(18.0).center(18.0, 18.0));
            t.cut_left(8.0);
            ui.text(&win.title, t, 13.0, 600, c.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimized_windows_have_a_picture_too() {
        use windows::Win32::System::WinRT::*;
        // The compositor wants one on its thread.
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        for (hwnd, minimized) in [(1, false), (2, true)] {
            st.wins.push(smooth_platform::wins::Win { hwnd, title: "Files".into(), aumid: String::new(), exe: String::new(), pid: 1, minimized, monitor: 0 });
            st.switch.push(hwnd);
        }
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let (w, h) = size(&st, ctx);
        let mut shown = vec![];
        let gfx = smooth_compose::Gfx::new().unwrap();
        gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
            p.inner(rect(0.0, 0.0, w, h), |p| {
                let mut ui = Ui::new(p, &st, ctx);
                draw(&mut ui);
                shown = ui.out.thumbs.iter().map(|t| t.0).collect();
            })
        })
        .unwrap();
        assert_eq!(shown, [1, 2]);
    }

    #[test]
    fn every_window_can_be_closed() {
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        assert!((1..=20).all(|n| grid(n, ctx).1 - 8.0 >= 120.0));
    }

    #[test]
    fn any_number_of_windows_fits_the_screen() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..60 {
                let (cols, tw, th) = grid(n, ctx);
                assert!(cols as f32 * tw + 2.0 * PAD <= w && n.div_ceil(cols) as f32 * th + 2.0 * PAD <= h * 0.8, "{n} on {w}x{h}");
                assert!(tw > 40.0, "{n} on {w}x{h}: {tw}");
            }
        }
    }

    #[test]
    fn the_chosen_card_stands_before_its_neighbours() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (1080.0, 1920.0), (2560.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            for n in 1..12 {
                for selected in 0..n {
                    let all = deal(n, selected, ctx);
                    let wide = front(n, ctx).1 * 2.0;
                    assert!(wide + 2.0 * PAD <= w && all.iter().all(|x| x.1.x > -0.1 && x.1.right() < wide + 0.1 && x.1.bottom() < h * 0.8), "{n} on {w}x{h}");
                    let mut seen: Vec<_> = all.iter().map(|x| x.0).collect();
                    seen.sort();
                    seen.dedup();
                    assert_eq!(seen.len(), n.min(5), "every window once");
                    let big = all.iter().max_by(|a, b| a.1.w.total_cmp(&b.1.w)).unwrap();
                    assert_eq!(big.0, selected);
                    assert_eq!(all.last().unwrap().0, selected, "in front of all others");
                    assert!((big.1.cx() - wide / 2.0).abs() < 0.1, "in the middle of the screen");
                }
            }
        }
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        assert_eq!(deal(7, 0, ctx).iter().map(|x| x.0).collect::<Vec<_>>(), [5, 2, 6, 1, 0]);
    }

    #[test]
    fn a_short_last_row_stands_in_the_middle() {
        let cells = |n, cols| (0..n).map(|i| cell(i, n, cols)).collect::<Vec<_>>();
        assert_eq!(cells(5, 3), [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.5, 1.0), (1.5, 1.0)]);
        assert_eq!(cells(4, 2), [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]);
        assert_eq!(cells(1, 1), [(0.0, 0.0)]);
    }

    #[test]
    fn wide_rather_than_tall() {
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let cols = |n| grid(n, ctx).0;
        assert_eq!((cols(1), cols(2), cols(3), cols(4)), (1, 2, 3, 2));
        assert_eq!((cols(5), cols(6), cols(7), cols(8), cols(9)), (3, 3, 4, 4, 3));
    }
}
