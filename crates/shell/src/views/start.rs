//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Part;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const COLS: usize = 6;
const TILE: f32 = 92.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const LINE: f32 = 36.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
// Keep persisted pins flat so ungrouping restores their original order.
pub fn ungroup(bar: &mut smooth_core::config::Bar, name: &str) {
    bar.start_folders.retain(|_, group| group != name);
}

fn tiles(st: &State) -> Vec<Result<String, String>> {
    let mut seen = std::collections::BTreeSet::new();
    pinned(st).into_iter().filter_map(|id| {
        let folder = st.cfg.bar.start_folders.get(&id);
        match &st.folder_view {
            Some(name) => (folder == Some(name)).then_some(Ok(id)),
            None => match folder {
                Some(name) => seen.insert(name.clone()).then(|| Err(name.clone())),
                None => Some(Ok(id)),
            },
        }
    }).collect()
}
#[cfg(test)]
#[test]
fn start_folders_preserve_order_and_do_not_change_bar_pins() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let original = st.pins().to_vec();
    st.cfg.bar.start_pins = Some(vec!["a".into(), "b".into(), "c".into()]);
    for id in ["a", "c"] { st.cfg.bar.start_folders.insert(id.into(), "Work".into()); }
    assert_eq!(tiles(&st), vec![Err("Work".into()), Ok("b".into())]);
    st.folder_view = Some("Work".into());
    assert_eq!(tiles(&st), vec![Ok("a".into()), Ok("c".into())]);
    st.folder_view = None;
    let group = st.cfg.bar.start_folders.values().next().unwrap().clone();
    ungroup(&mut st.cfg.bar, &group);
    assert_eq!(tiles(&st), vec![Ok("a".into()), Ok("b".into()), Ok("c".into())]);
    assert_eq!(st.pins(), original);
}

#[cfg(test)]
#[test]
fn start_is_as_high_as_what_it_shows() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
    st.apps = (0..60).map(|i| smooth_platform::apps::App { id: i.to_string(), name: i.to_string(), ..Default::default() }).collect();
    st.recent = vec![("a".into(), "a".into())];
    let pin = |n: usize| Some((0..n).map(|i| i.to_string()).collect::<Vec<_>>());
    st.cfg.bar.start_pins = pin(6);
    assert!(parts(&st).eq([Part::Pinned, Part::Recent]), "all apps are one click away");
    let low = size(&st, ctx).1;
    st.cfg.bar.start_pins = pin(12);
    assert_eq!((size(&st, ctx).1 - low).round(), TILE);
    assert!(!scrolls(&st, room(&st, ctx)));
    assert!(scrolls(&st, room(&st, Ctx { h: 380.0, ..ctx })), "a low screen");
    st.all_apps = true;
    assert!(parts(&st).eq([Part::Apps]) && scrolls(&st, room(&st, ctx)));
    st.all_apps = false;
    st.cfg.search.parts = vec![Part::Apps, Part::Recent];
    assert!(parts(&st).eq([Part::Apps, Part::Recent]), "nothing stands before them");
    let left = apps_alone(&st, room(&st, ctx)).unwrap();
    assert!((left - 5.4 * TILE).abs() < 1.0, "the files stay in sight: {left}");
    assert!(apps_alone(&st, room(&st, Ctx { h: 380.0, ..ctx })).is_none(), "a low screen: all of it scrolls");
    st.cfg.search.parts.clear();
    assert!(size(&st, ctx).1 > 0.0);
}
#[cfg(test)]
#[test]
fn a_sum_is_shown_large_until_something_else_is_chosen() {
    let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ask = |st: &mut State, q: &str| {
        st.drafts.insert(Field::Search, smooth_core::edit::TextBox::new(q));
        st.results = crate::search::results(st, q);
    };
    ask(&mut st, "15% of 249");
    assert_eq!(sum(&st).map(|h| h.title.as_str()), Some("37.35"));
    st.selected = 1;
    assert!(sum(&st).is_none());
    st.selected = 0;
    for q in ["249", "249+", "2026-"] {
        ask(&mut st, q);
        assert!(sum(&st).is_none(), "{q}");
    }
    ask(&mut st, "12*3+");
    assert_eq!(sum(&st).map(|h| (h.sub.as_str(), h.title.as_str())), Some(("12*3", "36")), "while one types on");
}

/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.parts.contains(&Part::Apps) {
        &st.apps
    } else {
        &[]
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

/// The sum that is typed, as long as nothing else among the results is chosen.
pub fn sum(st: &State) -> Option<&Hit> {
    st.results.first().filter(|h| searching(st) && st.selected == 0 && is_sum(h))
}
pub fn is_sum(h: &Hit) -> bool {
    h.icon == IconRef::Glyph(g::CALC)
}
const SUM: f32 = 156.0;
const TAPE: f32 = 36.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let inner = if sum(st).is_some() {
        SUM + if st.sums.is_empty() { 0.0 } else { 10.0 + st.sums.len() as f32 * TAPE } + 12.0 + 20.0
    } else if searching(st) {
        // The card beside them: 200 above its lines, of which an app has up to six.
        (ROWS as f32 * ROW).max(200.0 + 6.0 * LINE) + 12.0 + 20.0
    } else {
        // Of all apps so much that it is clear there is more below.
        parts(st).map(|p| height(st, p).min(HEAD + 5.4 * TILE)).sum::<f32>() + 10.0 + 40.0
    };
    (640.0, (PAD + 48.0 + 12.0 + inner + PAD).min(ctx.h - 24.0))
}

const HEAD: f32 = 34.0;
fn pin_rows(st: &State) -> usize {
    tiles(st).len().div_ceil(COLS).max(1)
}
/// The parts there is something to show for, from the top. All apps have the panel for themselves, behind a button beside the pins.
fn parts(st: &State) -> impl Iterator<Item = Part> + '_ {
    let pins = st.cfg.search.parts.contains(&Part::Pinned);
    st.cfg.search.parts.iter().copied().filter(move |p| match p {
        Part::Apps => !st.apps.is_empty() && (st.all_apps || !pins),
        _ if st.all_apps => false,
        Part::Recent => !st.recent.is_empty(),
        _ => true,
    })
}
/// All of a part, however long it is.
fn height(st: &State, p: Part) -> f32 {
    match p {
        Part::Pinned => 30.0 + pin_rows(st) as f32 * TILE,
        Part::Apps => HEAD + listed(st).len().div_ceil(COLS) as f32 * TILE,
        Part::Recent => HEAD + recent(st).div_ceil(2) as f32 * 48.0,
        Part::Places => HEAD + TILE,
    }
}
/// How high the list of all apps is when it stands among other parts and scrolls by itself, in a room `h` high.
fn apps_alone(st: &State, h: f32) -> Option<f32> {
    let others: f32 = parts(st).filter(|p| *p != Part::Apps).map(|p| height(st, p)).sum();
    let left = h - others - HEAD;
    (others > 0.0 && parts(st).any(|p| p == Part::Apps) && scrolls(st, h) && left >= 1.4 * TILE).then_some(left)
}
/// Whether there is more than fits into a room `h` high.
fn scrolls(st: &State, h: f32) -> bool {
    parts(st).map(|p| height(st, p)).sum::<f32>() > h + 0.5
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let top = a.cut_top(48.0);
    if st.folder_edit.is_some() {
        ui.field(top, Field::Folder, &format!("{}  ·  Enter", tr("Folder")), Some(g::FOLDER), 15.0);
    } else {
        // No box around it: there is nothing else to type into.
        let hint = tr("Apps, files, the web or a sum");
        let s = ui.spot(top, hint, 14.0, Act::Field(Field::Search));
        s.role = Role::Field;
        s.glow = None;
        let mut line = top.inset(6.0, 0.0);
        ui.p.icon(g::SEARCH, line.cut_left(20.0), 18.0, c.dim);
        line.cut_left(12.0);
        ui.edit(line, Field::Search, hint, 18.0);
    }
    a.cut_top(12.0);
    if let Some(h) = sum(st) {
        return big_sum(ui, a, h);
    }
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    if let Some(left) = apps_alone(st, a.h) {
        for p in parts(st) {
            if p == Part::Apps {
                heading(ui, &mut a, tr("All apps"));
                ui.out.body = Some((a.cut_top(left), height(st, p) - HEAD));
            } else {
                part(ui, &mut a, p);
            }
        }
    } else if scrolls(st, a.h) {
        ui.out.body = Some((a, parts(st).map(|p| height(st, p)).sum()));
    } else {
        for p in parts(st) {
            part(ui, &mut a, p);
        }
    }

    let me = foot.cut_left(260.0);
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    ui.p.fill(pic, 15.0, c.accent);
    let name = st.name();
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 13.5, 600, c.on_accent);
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    let named = (30.0 + 10.0 + ui.p.measure(name, 13.0, 600) + 14.0).min(me.w);
    ui.spot(rect(me.x - 4.0, me.y + 1.0, named + 4.0, me.h - 2.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0).center(36.0, 36.0);
        ui.sign(gl, b, 16.0, c.dim);
        let s = ui.spot(b, l, 18.0, act);
        s.tip = Some(l.into());
        if gl == g::POWER {
            s.alt = s.act.clone();
        }
    }
}
fn recent(st: &State) -> usize {
    st.recent.len().min(6)
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    ui.spot(q, &name, 16.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0));
    ui.center(&name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, ui.c.text);
}

/// The part that scrolls: the apps, or all of it.
pub fn body(ui: &mut Ui) {
    let mut a = ui.p.area();
    if apps_alone(ui.st, room(ui.st, ui.ctx)).is_some() {
        return all_apps(ui, &mut a);
    }
    for p in parts(ui.st) {
        part(ui, &mut a, p);
    }
}
/// What `draw` has for the parts, when the panel is as high as it wants to be.
fn room(st: &State, ctx: Ctx) -> f32 {
    crate::layout::popover(st, ctx, Rect::default(), size(st, ctx)).h - (PAD + 48.0 + 12.0 + 10.0 + 40.0 + PAD)
}
fn heading(ui: &mut Ui, a: &mut Rect, name: &str) {
    ui.text(name, a.cut_top(HEAD).inset(6.0, 0.0), 13.0, 600, ui.c.dim);
}
fn part(ui: &mut Ui, a: &mut Rect, p: Part) {
    match p {
        Part::Pinned => pins(ui, a),
        Part::Apps => {
            if ui.st.all_apps {
                let head = a.cut_top(HEAD);
                let label = format!("‹  {}", tr("Pinned"));
                let back = rect(head.x - 6.0, head.y + 2.0, ui.p.measure(&label, 13.0, 600).ceil() + 24.0, HEAD - 6.0);
                ui.spot(back, &label, 10.0, Act::AllApps(false));
                ui.text(&label, back.inset(12.0, 0.0), 13.0, 600, ui.c.text);
            } else {
                heading(ui, a, tr("All apps"));
            }
            all_apps(ui, a);
        }
        Part::Recent => {
            heading(ui, a, tr("Recent"));
            recents(ui, a);
        }
        Part::Places => {
            heading(ui, a, tr("Places"));
            for ((glyph, name, to), r) in places().into_iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
                let q = r.inset(4.0, 3.0);
                ui.spot(q, name, 16.0, Act::Url(to));
                ui.sign(glyph, rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0), 28.0, ui.c.text);
                ui.center(name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, ui.c.text);
            }
        }
    }
}
/// The folders everyone has.
fn places() -> [(char, &'static str, String); COLS] {
    let home = |name: &str, shell: &str| std::env::var("USERPROFILE").map(|h| format!("{h}\\{name}")).ok().filter(|p| std::path::Path::new(p).is_dir()).unwrap_or(shell.into());
    [
        ('\u{E8A5}', tr("Documents"), home("Documents", "shell:Personal")),
        ('\u{E896}', tr("Downloads"), home("Downloads", "shell:Downloads")),
        (g::PICTURE, tr("Pictures"), home("Pictures", "shell:My Pictures")),
        ('\u{E714}', tr("Videos"), home("Videos", "shell:My Video")),
        (g::SCREEN, tr("This PC"), "shell:MyComputerFolder".into()),
        (g::DELETE, tr("Recycle Bin"), "shell:RecycleBinFolder".into()),
    ]
}
fn all_apps(ui: &mut Ui, a: &mut Rect) {
    for row in listed(ui.st).chunks(COLS) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, &app.id);
        }
    }
}
fn recents(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    for row in st.recent[..recent(st)].chunks(2) {
        let line = a.cut_top(48.0);
        for (i, (name, path)) in row.iter().enumerate() {
            // The pictures begin where those of the apps above do.
            let x = line.x + line.w * (i as f32 / 2.0 + 0.5 / COLS as f32) - 20.0;
            let mut r = rect(x - 8.0, line.y + 2.0, line.x + line.w * (i + 1) as f32 / 2.0 - 6.0 - x + 8.0, line.h - 4.0);
            ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
            r.cut_left(8.0);
            ui.picture(&IconRef::File(path.clone()), r.cut_left(26.0).center(26.0, 26.0));
            r.cut_left(10.0);
            ui.text(name, r, 12.5, 400, c.text);
        }
    }
}
fn pins(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let header = a.cut_top(30.0).inset(6.0, 0.0);
    if let Some(name) = &st.folder_view {
        let label = format!("‹  {}  /  {name}", tr("Pinned"));
        let width = (ui.p.measure(&label, 13., 600).ceil() + 24.).min((header.w - 36.).max(0.));
        let back = rect(header.x, header.y + 1., width, header.h - 2.);
        ui.spot(back, &label, 10., Act::ViewFolder(None)).alt = Act::Open(What::Menu(Menu::StartFolder(name.clone())));
        let del = rect(header.right()-28., header.y+1., 28., 28.);
        ui.sign(g::DELETE, del, 14., c.dim);
        ui.spot(del, tr("Delete"), 9., Act::RemoveFolder(name.clone())).tip = Some(format!("{}: {name}", tr("Delete")));
        ui.text(&label, back.inset(12., 0.), 13., 600, c.text);
    } else {
        ui.text(tr("Pinned"), header, 13.0, 600, c.dim);
        if st.cfg.search.parts.contains(&Part::Apps) && !st.apps.is_empty() {
            let label = format!("{}  ›", tr("All apps"));
            let w = ui.p.measure(&label, 13.0, 600).ceil() + 24.0;
            let r = rect(header.right() + 6.0 - w, header.y + 1.0, w, header.h - 2.0);
            ui.spot(r, tr("All apps"), 10.0, Act::AllApps(true));
            ui.text(&label, r.inset(12.0, 0.0), 13.0, 600, c.dim);
        }
    }
    let pins = tiles(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    for row in pins.chunks(COLS) {
        for (id, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            match id {
                Ok(app) => tile(ui, r, app),
                Err(name) => {
                    let q = r.inset(4., 3.);
                    ui.spot(q, name, 16., Act::ViewFolder(Some(name.clone()))).alt = Act::Open(What::Menu(Menu::StartFolder(name.clone())));
                    ui.sign(g::FOLDER, rect(q.cx()-20., q.y+12., 40., 40.), 34., c.accent);
                    ui.center(name, rect(q.x+5., q.bottom()-28., q.w-10., 20.), 12., 400, c.text);
                }
            }
        }
    }
}

/// What was typed, what it comes to, and below that the sums copied before.
fn big_sum(ui: &mut Ui, mut a: Rect, h: &Hit) {
    let (st, c) = (ui.st, ui.c);
    let foot = a.cut_bottom(20.0);
    a.cut_bottom(12.0);
    let card = a.cut_top(SUM.min(a.h));
    ui.card(card);
    ui.spot(card, &format!("{} = {}", h.sub, h.title), 16.0, Act::Result(0));
    let r = card.inset(22.0, 0.0);
    ui.right(&h.sub, rect(r.x, r.y + 28.0, r.w, 24.0), 15.0, 400, c.dim);
    // Long numbers get smaller instead of being cut off.
    let size = (52.0 * r.w / ui.p.measure(&h.title, 52.0, 600).max(1.0)).min(52.0);
    ui.right(&h.title, rect(r.x, r.y + 58.0, r.w, 68.0), size, 600, c.text);
    a.cut_top(10.0);
    for (sum, value) in &st.sums {
        if a.h < TAPE {
            break;
        }
        let line = a.cut_top(TAPE).inset(0.0, 2.0);
        ui.spot(line, &format!("{sum} = {value}"), 10.0, Act::Copy(value.clone()));
        let mut r = line.inset(22.0, 0.0);
        let w = ui.p.measure(value, 13.5, 600).ceil() + 2.0;
        ui.right(value, r.cut_right(w), 13.5, 600, c.text);
        r.cut_right(12.0);
        ui.text(sum, r, 13.0, 400, c.dim);
    }
    let more = [("↓", tr("Other results"))];
    keys(ui, foot, [("Enter", tr("Copy"))].into_iter().chain(more.into_iter().filter(|_| st.results.len() > 1)));
}
fn keys(ui: &mut Ui, mut foot: Rect, all: impl Iterator<Item = (&'static str, &'static str)>) {
    let c = ui.c;
    for (key, what) in all {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let foot = a.cut_bottom(20.0);
    keys(ui, foot, [("↑ ↓", tr("Choose")), ("Ctrl + Enter", tr("As administrator"))].into_iter());
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    let shown = ROWS.min((a.h / ROW) as usize);
    // On a low screen not all of them fit: the chosen one is always among those that are seen.
    let first = (st.selected + 1).saturating_sub(shown);
    for (i, h) in st.results.iter().enumerate().skip(first).take(shown) {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 2.0);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(h.face(), r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.face(), IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match h.face() {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    // The button is always lit: more room below it than between the lines.
    side.cut_top(4.0);
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(4.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 16.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}
