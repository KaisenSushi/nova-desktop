//! Settings. Each page is a list of rows; every change applies at once.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const CTL_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

pub fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    logo(ui.p, top.cut_left(22.0).center(20.0, 20.0), c.text);
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(4.0);
    ui.field(nav.cut_top(34.0), Field::Settings, tr("Search"), Some(g::SEARCH), 13.0);
    nav.cut_top(8.0);
    // On a low screen they move closer together.
    let tall = (nav.h / Page::ALL.len() as f32).min(40.0);
    for x in Page::ALL {
        let r = nav.cut_top(tall).inset(0.0, 2.0);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 16.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(if seeking(ui.st) { tr("Search") } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    a.cut_bottom(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true, group: None, groups: vec![], page: p, heading: String::new(), found: vec![] };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    // Rows of a group lie on one card, and how far that goes is only known at its end.
    let mut list = List { ui, a: rect(a.x, a.y, a.w, 1e5), dry: true, group: None, groups: vec![], page: p, heading: String::new(), found: vec![] };
    rows(&mut list, p);
    list.end_group();
    for g in std::mem::take(&mut list.groups) {
        list.ui.p.fill(g, ROW_RADIUS, list.ui.c.card);
    }
    (list.a, list.dry) = (a, false);
    rows(&mut list, p);
}

/// Is something being looked for here?
pub fn seeking(st: &State) -> bool {
    !st.draft(Field::Settings).trim().is_empty()
}
/// Every row there is now, on all pages.
pub fn index(ui: &mut Ui) -> Vec<Row> {
    let w = W - NAV - 52.0;
    let mut l = List { ui, a: rect(0.0, 0.0, w, 1e5), dry: true, group: None, groups: vec![], page: Page::General, heading: String::new(), found: vec![] };
    for p in Page::ALL {
        (l.page, l.heading) = (p, String::new());
        page_rows(&mut l, p);
    }
    l.found
}
/// What was found, each a way to its row.
fn results(l: &mut List) {
    let st = l.ui.st;
    let found = settings_found(&st.rows, st.draft(Field::Settings).trim());
    if found.is_empty() {
        return l.note(tr("Nothing found"));
    }
    for (_, r) in found.into_iter().take(12) {
        let p = &r.place;
        let at = if p.section.is_empty() || p.section == page(p.page).1 { page(p.page).1.to_string() } else { format!("{} › {}", page(p.page).1, p.section) };
        if let Some(q) = l.card(&p.title, &at, 30.0) {
            // The first is the one that Enter opens.
            if l.ui.out.ring.is_none() {
                l.ui.out.ring = Some((q.inset(3.0, 2.0), ROW_RADIUS - 3.0));
            }
            l.ui.p.icon(g::RIGHT, rect(q.right() - CTL_PAD - 14.0, q.y, 14.0, q.h), 12.0, l.ui.c.dim);
            l.ui.spot(q.inset(3.0, 2.0), &p.title, ROW_RADIUS - 3.0, Act::Setting(p.clone())).detail = at;
        }
    }
}
fn rows(l: &mut List, p: Page) {
    if seeking(l.ui.st) { results(l) } else { page_rows(l, p) }
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// The card of the rows since the last heading, and all of them so far.
    group: Option<Rect>,
    groups: Vec<Rect>,
    page: Page,
    heading: String,
    found: Vec<Row>,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn end_group(&mut self) {
        if let Some(g) = self.group.take() {
            self.groups.push(g);
            self.a.cut_top(6.0);
        }
    }
    fn section(&mut self, s: &str) {
        self.heading = s.into();
        self.end_group();
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area, flush-aligned near the right edge of the card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| rect(r.x + ROW_PAD, r.y, (r.w - ROW_PAD - CTL_PAD).max(0.0), r.h))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 48.0 } else { 60.0 });
        let first = self.group.is_none();
        let g = self.group.get_or_insert(rect(r.x, r.y, r.w, 0.0));
        g.h = r.bottom() - g.y;
        if self.dry {
            if !title.is_empty() {
                self.found.push(Row { place: Place { page: self.page, section: self.heading.clone(), title: title.into() }, sub: sub.into() });
            }
            return None;
        }
        // The one that was looked for: it is scrolled to and stands out for a moment.
        if self.ui.st.sought.as_ref().is_some_and(|s| s.page == self.page && s.section == self.heading && s.title == title) && !seeking(self.ui.st) {
            self.ui.out.ring = Some((r.inset(3.0, 2.0), ROW_RADIUS - 3.0));
        }
        let c = self.ui.c;
        if !first {
            self.ui.p.fill(rect(r.x + ROW_PAD, r.y, r.w - 2.0 * ROW_PAD, 1.0), 0.0, c.text.alpha(0.07));
        }
        let q = rect(r.x + ROW_PAD, r.y, (r.w - ROW_PAD - CTL_PAD).max(0.0), r.h);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            // its light keeps clear of that of the row next to it
            self.ui.toggle(r.inset(3.0, 2.0), CTL_PAD - 3.0, ROW_RADIUS - 3.0, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer. As wide as what is chosen.
    fn select(&mut self, title: &str, sub: &str, label: &str, menu: Menu) {
        let text = self.ui.p.measure(label, 13.0, 600).ceil() + 1.0;
        let w = (text + 46.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.fill(r, 14.0, self.ui.c.track);
        self.ui.text(label, rect(r.x + 14.0, r.y, w - 46.0, r.h), 13.0, 600, self.ui.c.text);
        self.ui.p.icon(g::DOWN, rect(r.right() - 26.0, r.y, 12.0, r.h), 12.0, self.ui.c.dim);
        self.ui.spot(r, label, 14.0, Act::Open(What::Menu(menu))).detail = title.into();
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn gap_slider(&mut self, title: &str, gap: u8, most: u8, action: Slide) {
        let Some(mut q) = self.row(title, "", 224.0) else { return; };
        let value = q.cut_right(52.0);
        q.cut_right(12.0);
        let slider = rect(q.right() - 152.0, q.cy() - 14.0, 152.0, 28.0);
        self.ui.slider(slider, f32::from(gap) / f32::from(most), None, title, action);
        let pixels = (f32::from(gap) * self.ui.p.scale).round() as u32;
        self.ui.right(&format!("{pixels} px"), value, 12.5, 400, self.ui.c.text);
    }

    fn note(&mut self, s: &str) {
        self.end_group();
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

/// The blocks of the bar as they are listed, what is used most first.
const BLOCKS: [Island; 14] = [
    Island::Apps,
    Island::Status,
    Island::Music,
    Island::Tray,
    Island::Pill,
    Island::Memory,
    Island::Cpu,
    Island::Gpu,
    Island::Disk,
    Island::Network,
    Island::Github,
    Island::ScreenTime,
    Island::Wallpaper,
    Island::ShowDesktop,
];
macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Greeting"),
        Island::Music => tr("Music"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Gpu => tr("Graphics card"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

fn page_rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            let p = st.permanent;
            if p.asks() {
                l.section(tr("One more step"));
                l.note(if p.on {
                    tr("Nova Desktop takes over at your next sign-in.")
                } else {
                    tr("Permanent mode is off. Windows Explorer comes back with the next sign-in.")
                });
                l.button(tr("Restart"), tr("Save your work first"), tr("Restart now"), Act::Session(Session::Restart));
                l.button(tr("Sign out"), tr("Save your work first"), tr("Sign out now"), Act::Session(Session::SignOut));
                l.button(tr("Keep working"), "", tr("Later"), Act::PermanentLater);
            }
            if st.desk_old {
                l.section(tr("One more step for the update"));
                l.button(tr("The desktop still runs the version before it"), tr("Its icons are gone for a moment. Let copying finish first."), if st.desk_busy { tr("One moment") } else { tr("Restart it") }, Act::RenewDesktop);
            }
            l.section(tr("Basics"));
            if smooth_core::i18n::locales().len() > 1 {
                let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
                l.select(tr("Language"), "", label, Menu::Language);
            }
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.toggle(tr("Power screen"), tr("Power opens over the whole screen instead of a menu"), cfg.general.power_screen, |c| c.general.power_screen ^= true);
            l.toggle(tr("Gaming mode"), tr("Comes on by itself in full-screen games: the bar hides and background checks wait"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("Open apps"));
            l.pick(tr("Apps from last time"), tr("Opens them after you sign in, in their places"), picks!(cfg.general.reopen, general.reopen; tr("Ask") => Reopen::Ask, tr("Always") => Reopen::Always, tr("Never") => Reopen::Never));
            if !st.last.is_empty() {
                l.button(tr("Last time"), &crate::reopen::names(st, &st.last), tr("Open"), Act::Reopen(true));
            }
            l.section(tr("Workspaces"));
            for (n, w) in st.spaces.iter().enumerate() {
                let Some(q) = l.row(&format!("Win + Alt + {}", n + 1), &crate::reopen::names(st, &w.spots), 316.0) else { continue };
                let mut r = rect(q.right() - 316.0, q.cy() - 16.0, 316.0, 32.0);
                l.ui.button(r.cut_right(78.0), None, tr("Delete"), Kind::Normal, Act::DeleteWorkspace(n)).detail = w.name.clone();
                r.cut_right(8.0);
                l.ui.button(r.cut_right(70.0), None, tr("Open"), Kind::Normal, Act::OpenWorkspace(n)).detail = w.name.clone();
                r.cut_right(8.0);
                l.ui.field(r, Field::Workspace(n as u8), &w.name, None, 13.0);
            }
            if st.spaces.len() < smooth_core::reopen::WORKSPACES {
                l.button(tr("Save what is open now"), tr("The apps and their places, to open them together again"), tr("Save"), Act::SaveWorkspace);
            }
            l.section(tr("With Windows"));
            if !p.fixed() {
                l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            }
            l.switch(tr("Permanent mode"), if p.busy { tr("Windows asks for permission") } else { tr("Stops Explorer at sign-in to save RAM and CPU") }, p.on, Act::Permanent(!p.on));
            if p.fixed() {
                l.note(tr("To recover Explorer, hold left Shift + left Ctrl at sign-in, or run rollback.bat from the Nova Desktop folder in Program Files."));
            }
            l.section(tr("What Nova replaces"));
            if !p.fixed() {
                l.toggle(tr("Taskbar"), if cfg.general.replace_taskbar { "" } else { tr("The bar is off. To get back here, start Nova Desktop once more.") }, cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            }
            l.toggle(tr("Start and the Windows key"), tr("Also Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            if !p.fixed() {
                l.toggle(tr("File Explorer"), tr("Folders and Win+E open in Nova"), cfg.general.own_files, |c| c.general.own_files ^= true);
                l.toggle(tr("Desktop menu"), "", cfg.general.own_desktop, |c| c.general.own_desktop ^= true);
            }
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            if cfg.general.alt_tab {
                l.pick(tr("Alt+Tab shows"), "", picks!(cfg.general.switcher, general.switcher; tr("Windows") => Switcher::Grid, tr("Cards") => Switcher::Cards, tr("Compact") => Switcher::Compact));
            }
            l.toggle(
                tr("Clipboard history (Win+V)"),
                if cfg.feeds.clipboard { "" } else { tr("Needs “Remember what I copy”") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.toggle(tr("Volume pop-up"), "", cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.choose(tr("Snipping tool"), if cfg.general.smooth_snip { tr("Win+Shift+S or Print Screen") } else { tr("Win+Shift+S") }, &[
                (tr("Nova").into(), cfg.general.smooth_snip, Act::Set(Rc::new(|c| c.general.smooth_snip = true))),
                (tr("Windows").into(), !cfg.general.smooth_snip && cfg.general.windows_snip, Act::Set(Rc::new(|c| (c.general.smooth_snip, c.general.windows_snip) = (false, true)))),
                (tr("Off").into(), !cfg.general.smooth_snip && !cfg.general.windows_snip, Act::Set(Rc::new(|c| (c.general.smooth_snip, c.general.windows_snip) = (false, false)))),
            ]);
            if st.permanent.active {
                l.toggle(tr("Run window (Win+R)"), "", cfg.general.own_run, |c| c.general.own_run ^= true);
            }
        }
        Page::Look => {
            let dark = cfg.look.dark(st.look.dark);
            l.section(tr("Theme"));
            l.pick(tr("Colour"), "", picks!(cfg.look.theme, look.theme; tr("Black") => Theme::Dark, tr("White") => Theme::Light, tr("Like Windows") => Theme::Auto));
            if crate::dark::possible() || st.dark_tools {
                let is = |x| st.dark_tools && cfg.look.old_tools == x;
                l.choose(tr("Old Windows windows"), tr("Device Manager, Control Panel, Sound…"), &[
                    (tr("Off").into(), !st.dark_tools, Act::DarkTools(None)),
                    (tr("Black").into(), is(OldTools::Black), Act::DarkTools(Some(OldTools::Black))),
                    (tr("Frosted").into(), is(OldTools::Glass), Act::DarkTools(Some(OldTools::Glass))),
                ]);
            }
            l.section(tr("Material"));
            materials(l);
            if cfg.look.glass != Glass::Solid {
                if !st.look.transparency {
                    l.note(tr("Transparency effects are switched off in Windows, so there is no glass until they are on again."));
                } else if let Some(q) = l.row(tr("How solid the glass is"), "", 230.0) {
                    let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                    l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("How solid the glass is"), Slide::Tint);
                }
            }
            l.section(tr("Corners of all apps"));
            let (now, want) = st.corners;
            let round = want.or(now).filter(|r| *r > 0).unwrap_or(12);
            l.choose(tr("Windows and menus"), "", &[
                (tr("Like Windows").into(), want.is_none(), Act::Corners(None)),
                (tr("Square").into(), want == Some(0), Act::Corners(Some(0))),
                (tr("Round").into(), want.is_some_and(|r| r > 0), Act::Corners(Some(round))),
            ]);
            if let Some(r) = want.filter(|r| *r > 0) {
                l.gap_slider(tr("How round"), r, crate::corners::MOST, Slide::AllCorners);
            }
            if want != now {
                l.note(tr("This changes a file of Windows and keeps the original. Updates of Windows can undo it, and the anti-cheat of a game may object. It uses dwm-radius by nohuto."));
                l.button(tr("Change the corners"), tr("Save your work first. The screen goes black for a moment."), tr("Apply"), Act::CornersApply);
            }
            l.section(tr("App icons"));
            l.pick(tr("Style"), "", picks!(cfg.look.icons, look.icons; tr("Original") => Icons::Original, tr("Dark") => Icons::Dark, tr("Clear") => Icons::Clear, tr("Tinted") => Icons::Tinted));
            l.section(tr("Colours"));
            let tones: &[(&str, &str)] = if dark {
                &[("", "Black"), ("#141416", "Graphite"), ("#101820", "Slate"), ("#0a1228", "Navy"), ("#0a1a12", "Forest"), ("#1c0a12", "Wine"), ("#28111c", "Sakura"), ("#160c22", "Plum"), ("#071c22", "Ocean"), ("#1e1410", "Mocha")]
            } else {
                &[("", "White"), ("#f7f4ec", "Paper"), ("#eaf0f7", "Mist"), ("#e8f5ee", "Mint"), ("#fbecef", "Rose"), ("#fde3ec", "Sakura"), ("#f1ecfa", "Lilac"), ("#e2f2f5", "Ocean"), ("#f1e8da", "Sand"), ("#fbeadd", "Sunset")]
            };
            let glass = if dark { &cfg.look.black.glass } else { &cfg.look.white.glass };
            let tones = tones.iter().map(|&(hex, name)| Dot { value: hex, name: tr(name), letter: "", colour: smooth_core::color::Color::parse(hex).unwrap_or(smooth_core::color::Main::new(dark).glass) }).collect::<Vec<_>>();
            // A background and highlights that go together, at one press.
            let sets: &[(&str, &str)] = if dark {
                &[("|", "Plain"), ("#28111c|#ffa6c4", "Sakura"), ("#071c22|#5ad1e6", "Ocean"), ("#0a1a12|#7ee0a1", "Forest"), ("#1e1410|#ff9f6b", "Sunset"), ("#160c22|#c4a1ff", "Lavender")]
            } else {
                &[("|", "Plain"), ("#fde3ec|#d94f82", "Sakura"), ("#e2f2f5|#1f86a8", "Ocean"), ("#e8f5ee|#2f8f57", "Forest"), ("#fbeadd|#cf6a26", "Sunset"), ("#f1ecfa|#7f56cf", "Lavender")]
            };
            let sets = sets.iter().map(|&(v, name)| Dot { value: v, name: tr(name), letter: "", colour: smooth_core::color::Color::parse(v.split_once('|').map_or("", |x| x.1)).unwrap_or(l.ui.c.text) }).collect::<Vec<_>>();
            dots(l, tr("Ready-made"), tr("Background and highlights together"), &sets, &format!("{glass}|{}", cfg.look.accent), move |c, v| {
                let (glass, accent) = v.split_once('|').unwrap_or_default();
                *c.look.paint_mut(Paint::Glass, dark) = glass.into();
                c.look.accent = accent.into();
            });
            dots(l, tr("Background"), "", &tones, glass, move |c, v| *c.look.paint_mut(Paint::Glass, dark) = v);
            accent(l);
            l.section(tr("Exact colours"));
            for (title, p) in [(tr("Background"), Paint::Glass), (tr("Highlights"), Paint::Accent), (tr("Text"), Paint::Text), (tr("Quiet text"), Paint::Muted), (tr("Borders"), Paint::Border)] {
                paint(l, title, p);
            }
            l.button(tr("Colours of this theme"), tr("Text that could not be read is changed until it can"), tr("Reset"), Act::Set(Rc::new(move |c| {
                for p in Paint::ALL {
                    c.look.paint_mut(p, dark).clear();
                }
            })));
            l.section(tr("Motion"));
            l.pick(tr("Animations"), "", picks!(cfg.look.style, look.style; tr("Calm") => MotionStyle::Calm, tr("Jumpy") => MotionStyle::Springy, tr("None") => MotionStyle::None));
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.section(tr("Look"));
            l.gap_slider(tr("Bar corners"), cfg.bar.corners, Bar::CORNERS_MAX, Slide::Corners);
            l.gap_slider(tr("Panel corners"), cfg.bar.panel_corners, Bar::PANEL_CORNERS_MAX, Slide::PanelCorners);
            l.pick(
                tr("With a maximised window"),
                tr("One bar along the edge, or solid blocks"),
                picks!(cfg.bar.maximised, bar.maximised; tr("Solid bar") => Maximised::Join, tr("Glass bar") => Maximised::JoinGlass, tr("Darken") => Maximised::Darken, tr("Nothing") => Maximised::Ignore),
            );
            let start = super::bar::START.to_string();
            if cfg.bar.icons.contains_key(&start) {
                l.button(tr("Start button"), tr("A picture of your own"), tr("Use the logo"), Act::ResetIcon(start));
            } else {
                l.pick(tr("Start button"), "", picks!(cfg.bar.mark, bar.mark; tr("Windows logo") => Mark::Windows, tr("Nova logo") => Mark::Nova));
                l.button(tr("Picture for the start button"), "", tr("Choose a picture"), Act::ChooseIcon(start));
            }
            l.pick(
                tr("Clock style"),
                "",
                picks!(cfg.bar.clock_look, bar.clock_look; tr("One line") => ClockLook::Line, tr("Even") => ClockLook::Even, tr("Two lines") => ClockLook::Rows, tr("Time only") => ClockLook::Time),
            );
            if st.sound.mic.is_some() {
                l.toggle(tr("Microphone button"), tr("Switches the microphone off and on for all apps"), cfg.bar.mic, |c| c.bar.mic ^= true);
            }
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            l.pick(
                tr("Hide automatically"),
                tr("Touch the screen edge to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            let edge_label = if cfg.bar.edge == Edge::Bottom { tr("Gap below the bar") } else { tr("Gap above the bar") };
            l.gap_slider(edge_label, cfg.bar.edge_gap, Bar::GAP_MAX, Slide::EdgeGap);
            l.section(tr("Blocks"));
            l.note(tr("Drag anything on the bar to where you want it, or choose its block here."));
            let names = [tr("Left"), tr("Middle"), tr("Right")];
            // Always in the same order: a row that is changed stays under the pointer.
            for i in BLOCKS {
                let place = cfg.bar.place(i);
                let mut items: Vec<Pick> = names.iter().enumerate().map(|(b, name)| {
                    let on = place.is_some_and(|p| p.0 == b);
                    (*name, on, Rc::new(move |c: &mut Config| if !on { c.bar.put(i, b, usize::MAX) }) as Change)
                }).collect();
                if !i.fixed() {
                    items.push((tr("Off"), place.is_none(), Rc::new(move |c: &mut Config| c.bar.remove(i))));
                }
                l.pick(island_name(i), if i == Island::Music { tr("While something plays") } else { "" }, &items);
            }
            if cfg.bar.has(Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
            l.section(tr("Pinned icons"));
            l.button(tr("Tray icons"), tr("Any number of them, such as Discord"), tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            l.toggle(tr("Show all app tray icons"), tr("Extra icons stay in the tray overflow"), cfg.bar.all_tray_icons, |c| {
                c.bar.all_tray_icons ^= true;
                if c.bar.all_tray_icons {
                    c.bar.show(Island::Tray);
                }
            });
            if cfg.bar.has(Island::Pill) {
                l.section(tr("Greeting"));
                l.pick(
                    tr("Shows"),
                    "",
                    picks!(cfg.bar.shows, bar.shows; tr("Greeting") => Shows::Greeting, tr("My text") => Shows::Text, tr("Timer") => Shows::Timer, tr("Event") => Shows::Event, tr("All") => Shows::Everything),
                );
                if cfg.bar.shows == Shows::Text {
                    l.field(tr("My text"), tr("A reminder, or anything else"), Field::Greeting, tr("Drink some water"));
                }
            }
            l.section(tr("Apps"));
            l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let slider = rect(q.right() - 216.0, q.cy() - 14.0, 152.0, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.slider(slider, (size - Bar::ICON_SIZE_MIN) / range, None, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
            }
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Home => {
            l.section(tr("What it shows"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.pick(tr("Focus length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars and accounts"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Search => {
            l.section(tr("Start"));
            l.pick(tr("Start opens"), "", picks!(cfg.bar.start_in_middle, bar.start_in_middle; tr("Above the bar") => false, tr("In the centre") => true));
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.section(tr("Also search"));
            l.note(tr("Apps are always searched. Begin with f, s, a or > and a space to search only files, settings, apps or commands."));
            l.toggle(tr("Windows settings"), "", cfg.search.settings, |c| c.search.settings ^= true);
            l.toggle(tr("Files"), "", cfg.search.files, |c| c.search.files ^= true);
            l.toggle(tr("Folders"), "", cfg.search.folders, |c| c.search.folders ^= true);
            l.toggle(tr("Commands"), tr("Windows tools, and what the Run window understands"), cfg.search.commands, |c| c.search.commands ^= true);
            l.toggle(tr("Actions"), tr("Lock, sleep, timer, screenshot and the like"), cfg.search.actions, |c| c.search.actions ^= true);
            if cfg.search.disk() {
                l.section(tr("Where files are searched"));
                let usual = smooth_platform::files::usual();
                for p in cfg.search.places.as_ref().unwrap_or(&usual) {
                    let (path, all) = (p.clone(), usual.clone());
                    l.button(p, "", tr("Remove"), Act::Set(Rc::new(move |c| c.search.places.get_or_insert_with(|| all.clone()).retain(|x| *x != path))));
                }
                l.button(tr("Another folder"), "", tr("Choose"), Act::ChoosePlace);
                if cfg.search.places.is_some() {
                    l.button(tr("The usual folders"), "", tr("Reset"), Act::Set(Rc::new(|c| c.search.places = None)));
                }
            }
            l.section(tr("Hidden results"));
            for p in &cfg.search.hide {
                let pattern = p.clone();
                l.button(p, "", tr("Remove"), Act::Set(Rc::new(move |c| c.search.hide.retain(|x| *x != pattern))));
            }
            l.field(tr("Hide"), tr("A name or a pattern, then Enter"), Field::Hide, "*.log");
            l.section(tr("Start"));
            let off = Part::ALL.into_iter().filter(|p| !cfg.search.parts.contains(p));
            for (at, p) in cfg.search.parts.iter().copied().enumerate() {
                let Some(row) = l.row(part_name(p), "", 180.0) else { continue };
                for (offset, w, glyph, label, to) in [(176.0, 32.0, Some(g::UP), tr("Move up"), at.checked_sub(1)), (136.0, 32.0, Some(g::DOWN), tr("Move down"), Some(at + 1).filter(|t| *t < cfg.search.parts.len()))] {
                    let Some(to) = to else { continue };
                    let r = rect(row.right() - offset, row.cy() - 16.0, w, 32.0);
                    l.ui.button(r, glyph, "", Kind::Normal, Act::Set(Rc::new(move |c| c.search.parts.swap(at, to)))).detail = format!("{} · {label}", part_name(p));
                }
                let r = rect(row.right() - 96.0, row.cy() - 16.0, 96.0, 32.0);
                l.ui.button(r, None, tr("Hide"), Kind::Normal, Act::Set(Rc::new(move |c| c.search.parts.retain(|x| *x != p)))).detail = part_name(p).into();
            }
            for p in off {
                l.button(part_name(p), tr("Hidden"), tr("Show"), Act::Set(Rc::new(move |c| c.search.parts.push(p))));
            }
            l.section(tr("Learning"));
            l.toggle(tr("Learn what I open"), tr("What you use more, and what you picked for the same letters, comes first"), cfg.search.learn, |c| c.search.learn ^= true);
            if !st.learned.is_empty() {
                l.button(tr("What was learned"), tr("It is in one file on this computer and goes nowhere"), tr("Clear"), Act::Forget);
            }
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            l.section(tr("From apps"));
            if !smooth_platform::notify::service() {
                l.note(tr("The notification service of Windows is switched off on this computer. Until it is on again, no app can show any, here or in Windows."));
            }
            l.toggle(tr("Do not disturb"), if cfg.home.notifications { tr("New ones wait quietly in the home panel") } else { "" }, cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show app notifications"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait above the bar for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            if st.t3().is_some() {
                l.pick(
                    "T3 Code",
                    tr("A message above the bar, a click opens the thread"),
                    picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
                );
            }
            l.button(tr("Windows banners"), tr("Switch them off there if you see both"), tr("Open Windows settings"), Act::Url("ms-settings:notifications".into()));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
        }
        Page::Keys => {
            l.section(tr("Your choice"));
            l.pick(tr("Nova settings"), "", picks!(cfg.general.settings_key, general.settings_key; tr("Off") => 0, "Win+I" => 1, "Win+Shift+I" => 2));
            l.toggle(&format!("{} (Alt+Space)", tr("Quick search")), tr("In the middle of the screen, in any program"), cfg.general.find_key, |c| c.general.find_key ^= true);
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Alt + Space", tr("Quick search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + Alt + 1…9", tr("Open a workspace, see General")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let ready = matches!(st.update, crate::update::Stage::Ready(_));
            let version = format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION"));
            l.button(&version, &st.update.text(), if ready { tr("Install now") } else { tr("Check for updates") }, Act::Update);
            l.button(tr("Source code and licences"), "", tr("Open"), Act::Url(format!("https://github.com/{}", smooth_core::release::REPO)));
            if !st.permanent.fixed() {
                l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
            }
            l.section(tr("Privacy"));
            l.button(tr("Your data"), tr("Notes, clipboard and screen time stay in one folder on this PC"), tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
            l.note(tr("There is no account and no tracking. Which apps are open, and where their windows are, is remembered on this PC only, unless Apps from last time is set to Never. Only what you switch on goes online: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Nova Desktop looks for a new version only when you press the button above."));
            l.section(tr("Credits"));
            l.note(tr("Based on Smooth Desktop and Smooth (GPL 3.0) and WinRust (MIT or Apache 2.0). Free software under the GPL 3.0 licence, without any warranty. An independent project, not connected with Microsoft."));
        }
    }
}

fn part_name(p: Part) -> &'static str {
    match p {
        Part::Pinned => tr("Pinned"),
        Part::Apps => tr("All apps"),
        Part::Recent => tr("Recent files"),
        Part::Places => tr("Places"),
    }
}

/// A colour, and what it is written as.
fn paint(l: &mut List, title: &str, p: Paint) {
    let Some(mut q) = l.row(title, "", 150.0) else { return };
    let st = l.ui.st;
    let r = q.cut_right(110.0);
    l.ui.field(rect(r.x, q.cy() - 17.0, r.w, 34.0), Field::Colour(p), "", None, 13.0);
    if let Some(s) = l.ui.out.spots.last_mut() {
        s.label = title.into();
    }
    let c = st.cfg.look.paint(p, (st.look.dark, st.look.accent), st.accent);
    l.ui.p.circle(q.right() - 20.0, q.cy(), 10.0, c);
    l.ui.p.ring(q.right() - 20.0, q.cy(), 10.5, 1.0, 1.0, l.ui.c.faint, l.ui.c.faint);
}

/// One colour to choose.
struct Dot<'x> {
    value: &'x str,
    name: &'x str,
    letter: &'x str,
    colour: smooth_core::color::Color,
}
fn dots(l: &mut List, title: &str, sub: &str, all: &[Dot], cur: &str, set: impl Fn(&mut Config, String) + Copy + 'static) {
    let Some(q) = l.row(title, sub, all.len() as f32 * 31.0 + 11.0) else { return };
    let c = l.ui.c;
    let mut x = q.right() + 2.0;
    for d in all.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        l.ui.p.circle(r.cx(), r.cy(), 10.0, d.colour);
        // a black one on black
        l.ui.p.ring(r.cx(), r.cy(), 10.0, 1.0, 1.0, c.text.alpha(0.2), c.text);
        if !d.letter.is_empty() {
            l.ui.center(d.letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        let on = d.value.eq_ignore_ascii_case(cur);
        if on {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = d.value.to_string();
        let s = l.ui.spot(r, d.name, 13.0, Act::Set(Rc::new(move |c| set(c, v.clone()))));
        s.role = Role::Radio(on);
        s.detail = title.into();
    }
}

fn accent(l: &mut List) {
    let st = l.ui.st;
    let c = l.ui.c;
    let windows = st.look.accent.map_or(st.accent, |c| smooth_core::color::readable(smooth_core::color::rgb(c)));
    let mut all = vec![
        Dot { value: "", name: tr("Like the text"), letter: "", colour: c.text },
        Dot { value: "wallpaper", name: tr("From the wallpaper"), letter: "A", colour: st.accent },
        Dot { value: "windows", name: tr("As in Windows"), letter: "W", colour: windows },
    ];
    for (value, name) in [("#7aa2f7", "Blue"), ("#a78bfa", "Violet"), ("#f472b6", "Pink"), ("#fb7185", "Red"), ("#fb923c", "Orange"), ("#facc15", "Yellow"), ("#4ade80", "Green"), ("#2dd4bf", "Teal")] {
        all.push(Dot { value, name: tr(name), letter: "", colour: smooth_core::color::Color::parse(value).unwrap_or(c.text) });
    }
    dots(l, tr("Highlights"), tr("A: wallpaper, W: Windows"), &all, &st.cfg.look.accent, |c, v| c.look.accent = v);
}

/// What the panels are made of, each as a small picture of itself.
fn materials(l: &mut List) {
    use smooth_core::color::{rgb, Color};
    const TALL: f32 = 148.0;
    l.end_group();
    let area = l.a.cut_top(TALL);
    l.a.cut_top(8.0);
    let place = Place { page: l.page, section: l.heading.clone(), title: tr("Material").into() };
    if l.dry {
        l.found.push(Row { place, sub: [tr("Frosted glass"), tr("Liquid glass"), tr("Solid")].join(", ") });
        return;
    }
    if l.ui.st.sought.as_ref() == Some(&place) {
        l.ui.out.ring = Some((area, ROW_RADIUS));
    }
    let st = l.ui.st;
    let c = l.ui.c;
    let base = c.solid;
    let all = [
        (Glass::Live, tr("Frosted glass"), 0.80),
        (Glass::Liquid, tr("Liquid glass"), 0.42),
        (Glass::Solid, tr("Solid"), 1.0),
    ];
    for ((kind, name, much), r) in all.into_iter().zip(area.columns(3, 10.0)) {
        let on = st.cfg.look.glass == kind;
        l.ui.p.fill(r, ROW_RADIUS, if on { c.raised } else { c.card });
        let pic = rect(r.x + 8.0, r.y + 8.0, r.w - 16.0, TALL - 48.0);
        l.ui.p.fill_gradient(pic, 9.0, &[(0.0, rgb(0x2b2f3a)), (1.0, rgb(0xa9aebb))], true);
        l.ui.p.circle(pic.x + pic.w * 0.3, pic.cy() + 4.0, 24.0, rgb(0xe6e8ee));
        l.ui.p.circle(pic.x + pic.w * 0.72, pic.cy() - 8.0, 19.0, rgb(0x14161c));
        let plate = pic.inset(pic.w * 0.16, 20.0);
        l.ui.p.fill(plate, 14.0, base.alpha(much));
        if kind == Glass::Liquid {
            for i in 1..7 {
                let i = i as f32;
                l.ui.p.stroke(plate.inset(i, i), 14.0 - i, 1.0, Color::WHITE.alpha(0.34 * (1.0 - i / 7.0).powi(2)));
            }
            l.ui.p.stroke(plate, 14.0, 1.2, Color::WHITE.alpha(0.75));
        } else {
            l.ui.p.stroke(plate, 14.0, 1.0, c.line);
        }
        l.ui.center(name, rect(r.x, r.bottom() - 38.0, r.w, 34.0), 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        let s = l.ui.spot(r, name, ROW_RADIUS, Act::Set(Rc::new(move |c| c.look.glass = kind)));
        s.role = Role::Radio(on);
        s.detail = tr("Material").into();
        if on {
            l.ui.p.stroke(r, ROW_RADIUS, 1.5, c.accent);
        }
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

#[cfg(test)]
#[test]
fn every_block_of_the_bar_can_be_placed() {
    assert!(Island::ALL.iter().all(|i| BLOCKS.contains(i)));
}
