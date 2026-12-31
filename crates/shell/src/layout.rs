//! Where the blocks of one screen go, and what is in them.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{blocks, fit_apps, Item};
use smooth_core::{rect, Rect};

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
pub fn bar_depth(st: &State) -> f32 {
    bar::H + f32::from(st.cfg.bar.edge_gap)
}

/// The full strip that maximised windows leave clear. They end right at the bar if it is one piece then.
pub fn reserved_depth(st: &State) -> f32 {
    if st.cfg.bar.maximised.joins() {
        bar::H
    } else {
        bar_depth(st) + f32::from(st.cfg.bar.work_area_gap)
    }
}
/// The bar in one piece: as high as the blocks, along all of the edge.
pub fn strip(st: &State, ctx: Ctx) -> Rect {
    let h = bar::H;
    rect(0.0, if st.cfg.bar.edge == Edge::Bottom { ctx.h - h } else { 0.0 }, ctx.w, h)
}

/// Only the greeting stands apart from its neighbours: it has a size of its own, and comes out without them.
fn between(a: Island, b: Island) -> f32 {
    if a == Island::Pill || b == Island::Pill {
        GAP
    } else {
        0.0
    }
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `joined`: the bar is one piece and lies on the edge.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, joined: bool) -> Vec<(Island, Rect)> {
    let mut items = st.cfg.bar.blocks().map(|v| v.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).filter(|i| i.kind == Island::Apps || i.w > 0.0).collect::<Vec<_>>());
    // The apps take what the others leave.
    let n = st.buttons_on(ctx.monitor).len();
    loop {
        let inside: f32 = items.iter().map(|v| v.iter().map(|i| i.w).sum::<f32>() + v.windows(2).map(|p| between(p[0].kind, p[1].kind)).sum::<f32>()).sum();
        let gaps = items.iter().filter(|v| !v.is_empty()).count().saturating_sub(1) as f32 * GAP;
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - inside - gaps);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and the greeting is the last of those to go.
        let out = |pill: bool| items.iter().rev().flatten().map(|i| i.kind).find(|i| !i.fixed() && (*i == Island::Pill) == pill);
        let Some(out) = out(false).or_else(|| out(true)) else { break };
        items.iter_mut().for_each(|v| v.retain(|i| i.kind != out));
    }
    for i in items.iter_mut().flatten().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let (row, gap) = (bar::H, if joined { 0.0 } else { f32::from(st.cfg.bar.edge_gap) });
    let line = if bottom { ctx.h - gap - row / 2.0 } else { gap + row / 2.0 };
    let place = |i: Island| {
        let h = if i == Island::Pill { bar::pill_height(st) } else { bar::H };
        // A taller pill, with a notification, keeps to the edge of its neighbours.
        let rest = if h > row { bar::H } else { h };
        (if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, h)
    };
    blocks(&items, ctx.w, GAP, MARGIN, between).into_iter().map(|p| (p.kind, rect(p.x, place(p.kind).0, p.w, place(p.kind).1))).collect()
}

pub const HELD: (usize, usize) = (usize::MAX, 0);
/// The glass under what is in the blocks: one piece for everything that touches. Named by the block and the piece in it.
/// `held` is on its way with the pointer and has a piece of its own, `HELD`.
pub fn plates(st: &State, places: &[(Island, Rect)], held: Option<Island>) -> Vec<((usize, usize), Rect)> {
    let mut out: Vec<((usize, usize), Rect)> = vec![];
    for (b, block) in st.cfg.bar.blocks().into_iter().enumerate() {
        let mut piece = 0;
        for i in block {
            let Some((_, r)) = places.iter().find(|p| p.0 == *i) else { continue };
            if *i == Island::Pill {
                piece += 1;
                continue;
            }
            if held == Some(*i) {
                // The same name wherever it is, or it would trade its glass with its neighbours.
                if out.iter().any(|p| p.0 == (b, piece)) {
                    piece += 1;
                }
                out.push((HELD, *r));
                continue;
            }
            match out.iter_mut().find(|p| p.0 == (b, piece)) {
                Some((_, whole)) => whole.w = r.right() - whole.x,
                None => out.push(((b, piece), *r)),
            }
        }
    }
    out
}

/// Without the greeting on the bar, what cannot wait comes up above the block with the clock: beside the panel that is
/// open there (`open`), or on its far side.
pub fn popup(st: &State, sh: &Shared, ctx: Ctx, places: &[(Island, Rect)], open: Option<Rect>) -> Option<Rect> {
    if places.iter().any(|p| p.0 == Island::Pill) || !st.speaks() {
        return None;
    }
    // One that has lost its place on the bar for want of room is still wanted here.
    let (w, h) = bar::size(st, sh, ctx, Island::Pill);
    let right = places.iter().find(|p| p.0 == Island::Status).map_or(ctx.w - MARGIN, |p| p.1.right());
    let (depth, bottom) = (bar_depth(st) + 12.0, st.cfg.bar.edge == Edge::Bottom);
    let r = rect((right - w).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN)), if bottom { ctx.h - depth - h } else { depth }, w, h);
    let meets = |o: &Rect| r.x < o.right() + GAP && o.x < r.right() + GAP && r.y < o.bottom() + GAP && o.y < r.bottom() + GAP;
    Some(match open.filter(meets) {
        Some(o) if o.x - GAP - w >= MARGIN => rect(o.x - GAP - w, r.y, w, h),
        Some(o) => rect(r.x, if bottom { (o.y - GAP - h).max(MARGIN) } else { (o.bottom() + GAP).min(ctx.h - h - MARGIN) }, w, h),
        None => r,
    })
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let row = if st.cfg.bar.has(Island::Pill) { bar::pill_height(st) } else { bar::H };
    let inset = f32::from(st.cfg.bar.edge_gap) + row + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let depth = bar_depth(st);
    let bottom = ctx.h - depth;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(depth - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let depth = bar_depth(st) + GAP;
    if if bottom { y > ctx.h - depth } else { y < depth } {
        return above(st, ctx, rect(x, if bottom { ctx.h - depth } else { depth }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

/// In the middle of the screen, but never over the bar.
pub fn raised(st: &State, ctx: Ctx, from: Rect, s: (f32, f32)) -> Rect {
    let (m, low) = (middle(ctx, s), popover(st, ctx, from, s));
    rect(m.x, if st.cfg.bar.edge == Edge::Bottom { m.y.min(low.y) } else { m.y.max(low.y) }, low.w, low.h)
}
/// The quick search: its line stays where it is while the list under it grows.
pub fn upper(ctx: Ctx, s: (f32, f32)) -> Rect {
    let y = (ctx.h * 0.2).min(ctx.h - s.1 - MARGIN).max(MARGIN);
    rect(((ctx.w - s.0) / 2.0).round(), y.round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        // These tests are about the layout with the apps in the middle.
        st.cfg.bar.put(Island::Apps, 1, 0);
        (Ctx { apps: 0, monitor: 0, w, h }, st)
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    fn of(v: &[(Island, Rect)], i: Island) -> Rect {
        v.iter().find(|p| p.0 == i).unwrap_or_else(|| panic!("{i:?} in {v:?}")).1
    }
    fn pin(st: &mut State, key: &str) {
        st.cfg.bar.toggle_tray_pin(key);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = key.into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
    }
    #[test]
    fn the_left_block_is_there_only_with_something_in_it() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, false);
        assert_eq!(original.iter().map(|p| p.0).collect::<Vec<_>>(), [Island::Apps, Island::Status]);
        pin(&mut st, "app:chat:1");
        let shown = islands(&st, &sh, &mut ctx, false);
        assert_eq!((of(&shown, Island::Tray).x, of(&shown, Island::Apps)), (MARGIN, of(&original, Island::Apps)), "nobody has to move for it");
        assert_eq!(plates(&st, &shown, None).iter().map(|p| p.0).collect::<Vec<_>>(), [(0, 0), (1, 0), (2, 0)]);
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, false), original);
        st.tray[0].hidden = false;
        for i in 2..=40 {
            pin(&mut st, &format!("app:chat:{i}"));
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.32, "{width}");
    }
    #[test]
    fn the_apps_are_in_the_middle_and_the_clock_is_at_the_end() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for edge in [Edge::Bottom, Edge::Top] {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.edge = edge;
                let v = islands(&st, &sh, &mut ctx, false);
                let (apps, clock) = (of(&v, Island::Apps), of(&v, Island::Status));
                assert!((apps.cx() - w / 2.0).abs() <= 1.0 && clock.right() == w - MARGIN, "{v:?}");
                let gap = if edge == Edge::Bottom { h - apps.bottom() } else { apps.y };
                assert_eq!((gap, apps.h), (5.0, 40.0));
            }
        }
    }
    #[test]
    fn in_one_piece_it_is_no_higher_and_lies_on_the_edge() {
        let sh = shared();
        for edge in [Edge::Bottom, Edge::Top] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.edge = edge;
            let (apart, one) = (islands(&st, &sh, &mut ctx, false), islands(&st, &sh, &mut ctx, true));
            let (strip, apps) = (strip(&st, ctx), of(&one, Island::Apps));
            assert_eq!((strip.w, strip.h, strip.y), (1920.0, bar::H, if edge == Edge::Bottom { 1080.0 - bar::H } else { 0.0 }));
            assert_eq!((apps.y, apps.h), (strip.y, strip.h), "what is on it is in its middle");
            assert!(apart.iter().zip(&one).all(|(a, b)| a.1.x == b.1.x && a.1.w == b.1.w), "nothing moves along the bar");
            assert_eq!(reserved_depth(&st), strip.h, "a maximised window ends where it begins");
        }
    }
    #[test]
    fn what_touches_shares_one_piece_of_glass() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.right = vec![Island::Cpu, Island::Pill, Island::Memory, Island::Status];
        let v = islands(&st, &sh, &mut ctx, false);
        // A block in the hand has the same glass wherever it is.
        for (i, _) in v.iter().filter(|p| p.0 != Island::Pill) {
            let held = plates(&st, &v, Some(*i));
            assert_eq!(held.iter().filter(|p| p.0 == HELD).count(), 1);
            assert!(held.iter().enumerate().all(|(n, p)| held[..n].iter().all(|q| q.0 != p.0)), "{held:?}");
        }
        let p = plates(&st, &v, None);
        assert_eq!(p.iter().map(|p| p.0).collect::<Vec<_>>(), [(1, 0), (2, 0), (2, 1)]);
        assert_eq!(p[2].1, rect(of(&v, Island::Memory).x, of(&v, Island::Memory).y, w_of(&v, Island::Memory) + w_of(&v, Island::Status), 40.0));
        assert!(of(&v, Island::Pill).x - p[1].1.right() == GAP && p[2].1.x - of(&v, Island::Pill).right() == GAP);
        fn w_of(v: &[(Island, Rect)], i: Island) -> f32 {
            v.iter().find(|p| p.0 == i).unwrap().1.w
        }
    }
    #[test]
    fn without_a_greeting_news_come_up_above_the_clock() {
        let sh = shared();
        for edge in [Edge::Bottom, Edge::Top] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.edge = edge;
            let v = islands(&st, &sh, &mut ctx, false);
            assert_eq!(popup(&st, &sh, ctx, &v, None), None);
            st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(9));
            assert_eq!(islands(&st, &sh, &mut ctx, false), v, "the bar stays as it is");
            let (r, clock, strip) = (popup(&st, &sh, ctx, &v, None).unwrap(), of(&v, Island::Status), strip(&st, ctx));
            assert_eq!(r.right(), clock.right());
            assert!(r.bottom() <= strip.y || r.y >= strip.bottom(), "{r:?} {strip:?}");
            // Beside a panel that is open there, and beyond one that leaves no room.
            for w in [384.0, 1900.0] {
                let o = popover(&st, ctx, clock, (w, 500.0));
                let r = popup(&st, &sh, ctx, &v, Some(o)).unwrap();
                assert!(r.right() <= o.x || r.bottom() <= o.y || r.y >= o.bottom(), "{r:?} {o:?}");
                assert!(r.x >= MARGIN && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN);
            }
            st.cfg.bar.show(Island::Pill);
            let v = islands(&st, &sh, &mut ctx, false);
            assert_eq!(popup(&st, &sh, ctx, &v, None), None, "with a greeting it says so itself");
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, false);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - 5.0 - bar::H - 10.0);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        Island::ALL.iter().for_each(|i| st.cfg.bar.show(*i));
        for w in [2560.0, 1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, false);
            for must in [Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            assert!(v.windows(2).all(|p| p[1].1.x >= p[0].1.right() - 0.01), "{v:?} on {w}");
            assert!(v[0].1.x >= MARGIN && v[v.len() - 1].1.right() <= w - MARGIN + 1.0, "{v:?} on {w}");
        }
    }
    #[test]
    fn the_quick_search_keeps_its_line_in_place() {
        let ctx = screen(1920.0, 1080.0).0;
        let (line, list) = (upper(ctx, (680.0, 60.0)), upper(ctx, (680.0, 520.0)));
        assert_eq!((line.x, line.y), (list.x, list.y));
        let r = upper(screen(1024.0, 560.0).0, (680.0, 520.0));
        assert!(r.y >= MARGIN && r.bottom() <= 560.0);
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
