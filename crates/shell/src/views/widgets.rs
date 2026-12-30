//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Island;
use smooth_core::date::Date;
use smooth_core::i18n::{capital, span, tr, weekday, weekday_short};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 379.0),
        What::Windows(id) => {
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            let (w, h) = strip(st, ctx, id).size;
            (w, (h + keys).min(max))
        }
        What::Group(id) => {
            let n = st.members(id, ctx.monitor).len().max(1);
            (n.min(GROUPED) as f32 * CELL + 16.0, (n.div_ceil(GROUPED) as f32 * CELL + 16.0).min(max))
        }
        What::Widget(i) => match i {
            Island::Memory => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0 + 42.0),
            Island::Cpu => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.buttons_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Group(id) => {
            // Only the pictures; a name comes up under the pointer.
            for (n, t) in st.members(id, ui.ctx.monitor).iter().enumerate() {
                let r = rect(8.0 + (n % GROUPED) as f32 * CELL, 8.0 + (n / GROUPED) as f32 * CELL, CELL, CELL).inset(2.0, 2.0);
                let name = super::bar::button_name(st, &t.id, ui.ctx.monitor);
                let s = ui.spot(r, &name, 12.0, Act::None);
                (s.act, s.alt) = super::bar::button_acts(&t.id);
                s.tip = Some(name);
                draw_sprite(ui.p, &c, &super::bar::face(st, &t.id), r.center(30.0, 30.0));
                if !t.windows.is_empty() {
                    ui.p.fill(rect(r.cx() - 3.0, r.bottom() - 4.0, 6.0, 2.5), 1.25, if st.alert(t) { c.warn } else { c.accent });
                }
            }
            return;
        }
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            let name = match st.freed {
                Some(None) => tr("Cleaning up…").to_string(),
                Some(Some(0)) => tr("Nothing to clean up").to_string(),
                Some(Some(n)) => tr("Freed {}").replace("{}", &bytes(n)),
                None => tr("Clean up the background").to_string(),
            };
            ui.button(a.cut_bottom(34.0), None, &name, Kind::Normal, Act::Clean).tip = Some(tr("Ends what Windows keeps running for nothing. Your apps stay").into());
            a.cut_bottom(8.0);
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            top(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.buttons_on(ui.ctx.monitor);
            grid(ui, &tasks[ui.ctx.apps.min(tasks.len())..], 5);
        }
        _ => {}
    }
}

/// Apps side by side, with their names.
fn grid(ui: &mut Ui, tasks: &[smooth_core::tasks::Task], columns: usize) {
    let (st, c) = (ui.st, ui.c);
    for (n, t) in tasks.iter().enumerate() {
        let r = rect(12.0 + (n % columns) as f32 * 84.0, 12.0 + (n / columns) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
        let name = super::bar::button_name(st, &t.id, ui.ctx.monitor);
        let s = ui.spot(r, &name, 14.0, Act::None);
        (s.act, s.alt) = super::bar::button_acts(&t.id);
        draw_sprite(ui.p, &ui.c, &super::bar::face(st, &t.id), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
        ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
        if !t.windows.is_empty() {
            let col = if st.alert(t) { c.warn } else { c.accent };
            ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
        }
    }
}
/// The apps of a group: how many stand side by side, and the room each has.
const GROUPED: usize = 6;
const CELL: f32 = 50.0;

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}") } else { format!("{p:.0}") };
    smooth_core::i18n::percent(if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in
        row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))), (tr("Humidity"), smooth_core::i18n::percent(w.humidity.round()))])
    {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { smooth_core::i18n::percent(rain.round()) } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Home)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !(st.cfg.home.media || super::home::greets_with(st, smooth_core::config::Shows::Music)) || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.previews(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let row = strip(st, ui.ctx, id);
    for (n, r) in &row.cards {
        let w = list[*n];
        let on = w.hwnd == st.active;
        if on {
            ui.p.fill(*r, 12.0, c.track);
        }
        ui.spot(*r, &w.title, 12.0, Act::Window(w.hwnd)).role = Role::Radio(on);
        preview(ui, w, *r, true, player);
    }
    if row.pages > 1 {
        let (a, middle) = (ui.p.area(), row.size.1 / 2.0);
        // The way on comes first, so that it keeps its place for the keyboard when the way back appears.
        for (x, glyph, label, by, more) in [(a.right() - ARROW / 2.0, g::RIGHT, tr("More windows"), 1, row.page + 1 < row.pages), (a.x + ARROW / 2.0, g::LEFT, tr("Windows before"), -1, row.page > 0)] {
            let b = rect(x - 14.0, middle - 14.0, 28.0, 28.0);
            if more {
                ui.icon_button(b, glyph, label, Act::MorePreviews(by));
            } else {
                ui.sign(glyph, b, 15.0, c.faint.alpha(0.2));
            }
        }
    }
}

/// The windows of an app next to each other, each in its own shape.
pub struct Strip {
    /// Which window, and where.
    cards: Vec<(usize, Rect)>,
    size: (f32, f32),
    pub page: usize,
    pub pages: usize,
}
const EDGE: f32 = 10.0;
const GAP: f32 = 6.0;
const ARROW: f32 = 34.0;
/// Around the picture on a card: the name above it, and what is left free.
const FRAME: (f32, f32) = (16.0, 42.0);
/// How high a picture is, and how small it may get before there are several pages.
const SHOT: f32 = 146.0;
const LEAST: f32 = 0.6;

/// As large as fits side by side; `shapes` is width by height of each window.
fn arrange(shapes: &[f32], most: f32, page: usize) -> Strip {
    let wide = |s: &f32, k: f32| (SHOT * k * s.clamp(0.7, 1.9)).max(112.0).round() + FRAME.0;
    let all = |k: f32| shapes.iter().map(|s| wide(s, k)).sum::<f32>() + GAP * (shapes.len().max(1) - 1) as f32 + 2.0 * EDGE;
    let k = (0..=16).map(|i| 1.0 - i as f32 * (1.0 - LEAST) / 16.0).find(|k| all(*k) <= most);
    let high = (SHOT * k.unwrap_or(LEAST)).round() + FRAME.1;
    // Whole cards on every page, as many as there is room for.
    let mut pages: Vec<Vec<(usize, f32)>> = vec![vec![]];
    let room = if k.is_some() { f32::INFINITY } else { most - 2.0 * (EDGE + ARROW) };
    let mut used = 0.0;
    for (n, s) in shapes.iter().enumerate() {
        let w = wide(s, k.unwrap_or(LEAST));
        if used + w > room && used > 0.0 {
            pages.push(vec![]);
            used = 0.0;
        }
        used += w + GAP;
        pages.last_mut().unwrap().push((n, w));
    }
    // The last page is as full as the others, with some that were on the one before.
    if let [.., before, last] = pages.as_mut_slice() {
        let mut used: f32 = last.iter().map(|c| c.1 + GAP).sum();
        for c in before.iter().rev() {
            if used + c.1 > room {
                break;
            }
            used += c.1 + GAP;
            last.insert(0, *c);
        }
    }
    let (count, page) = (pages.len(), page.min(pages.len() - 1));
    let side = EDGE + if count > 1 { ARROW } else { 0.0 };
    let width = |p: &Vec<(usize, f32)>| p.iter().map(|c| c.1 + GAP).sum::<f32>() - GAP;
    // The panel keeps its size from page to page.
    let widest = pages.iter().map(width).fold(0.0, f32::max);
    let mut x = side + (widest - width(&pages[page])) / 2.0;
    let cards = pages[page].iter().map(|(n, w)| {
        let r = rect(x, EDGE, *w, high);
        x += w + GAP;
        (*n, r)
    }).collect();
    Strip { cards, size: (widest.max(112.0 + FRAME.0) + 2.0 * side, high + 2.0 * EDGE), page, pages: count }
}
pub fn strip(st: &State, ctx: Ctx, id: &str) -> Strip {
    let shape = |w: &&Win| smooth_platform::wins::place(w.hwnd).map_or(1.6, |(r, _)| r.w.max(1.0) / r.h.max(1.0));
    arrange(&st.previews(id, ctx.monitor).iter().map(shape).collect::<Vec<_>>(), ctx.w - 24.0, st.preview_page)
}

/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    // Nothing behind it: that would show as grey strips beside a window of another shape. The window manager keeps the last
    // picture of a minimized one as well.
    ui.out.thumbs.push((w.hwnd, shot));
    if !ui.st.blank.contains(&w.hwnd) {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if let Some(id) = ui.st.owner.get(&w.hwnd) {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.cfg.home.media = true;
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn windows_stand_side_by_side_and_get_smaller_before_they_get_pages() {
        let most = 1896.0;
        for n in 1..40 {
            for page in 0..8 {
                let s = arrange(&(0..n).map(|i| [1.78, 0.6, 1.2, 3.0][i % 4]).collect::<Vec<_>>(), most, page);
                assert!(s.size.0 <= most && s.size.1 <= SHOT + FRAME.1 + 2.0 * EDGE && s.page < s.pages, "{n}");
                assert!(s.cards.iter().all(|c| c.1.y == EDGE && c.1.x >= EDGE && c.1.right() <= s.size.0 - EDGE + 0.5), "{n}: one row, inside");
                assert!(s.cards.windows(2).all(|w| w[0].1.right() < w[1].1.x && w[0].0 + 1 == w[1].0));
            }
        }
        let of = |n: usize| arrange(&vec![1.78; n], most, 0);
        assert_eq!((of(1).cards[0].1.h, of(6).cards[0].1.h), (of(6).cards[0].1.h, SHOT + FRAME.1), "six of them are as large as one");
        assert!(of(9).pages == 1 && of(9).cards[0].1.h < of(6).cards[0].1.h);
        assert!(of(30).pages > 1);
        // Every window is on a page, and none of them is nearly empty.
        let pages = of(30).pages;
        let seen: std::collections::BTreeSet<usize> = (0..pages).flat_map(|p| arrange(&[1.78; 30], most, p).cards.into_iter().map(|c| c.0)).collect();
        assert_eq!(seen.len(), 30);
        assert_eq!(arrange(&[1.78; 30], most, pages - 1).cards.len(), of(30).cards.len());
        assert_eq!(arrange(&[1.78; 30], most, 99).page, pages - 1);
        assert!(arrange(&[], most, 0).cards.is_empty());
    }
    #[test]
    fn previews_keep_their_order() {
        let mut st = example();
        st.owner.insert(2, "Player".into());
        st.wins.insert(0, Win { hwnd: 2, ..st.wins[0].clone() });
        st.came = vec![1, 2];
        assert_eq!(st.previews("Player", 1).iter().map(|w| w.hwnd).collect::<Vec<_>>(), [1, 2], "though the second is in front");
        assert_eq!(st.windows_on("Player", 1)[0].hwnd, 2);
    }
    #[test]
    fn a_minimized_window_has_a_live_picture_too() {
        // This is what was missing: only its icon was shown.
        use windows::Win32::System::WinRT::*;
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let mut st = example();
        st.owner.insert(2, "Player".into());
        st.wins.push(Win { hwnd: 2, minimized: true, ..st.wins[0].clone() });
        let ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let (w, h) = size(&st, ctx, &what);
        let gfx = smooth_compose::Gfx::new().unwrap();
        let mut shown = vec![];
        gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| p.inner(rect(0.0, 0.0, w, h), |p| {
            let mut ui = Ui::new(p, &st, ctx);
            draw(&mut ui, &what);
            shown = ui.out.thumbs.iter().map(|t| t.0).collect();
        })).unwrap();
        assert_eq!(shown, [1, 2]);
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }
}
