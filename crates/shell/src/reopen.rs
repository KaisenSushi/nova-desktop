//! The apps that were open last time, and workspaces: sets of apps that open in their places. What is remembered and what goes
//! where is decided in `core/reopen.rs`.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Reopen;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::reopen::{missing, Opening, Spot, Workspace, WORKSPACES};
use smooth_core::{rect, Rect};
use smooth_platform::{self as os, notify, taskbar, util, wins};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long the question stands in the bar. After that it is still in the settings.
const ASK: Duration = Duration::from_secs(60);
/// How long a window that comes up is still put in its place.
const PLACES: Duration = Duration::from_secs(60);
/// Programs that start by themselves get this long for it.
const LATE: u64 = 20_000;

#[derive(Default)]
pub struct Reopening {
    /// Whether a window is one to remember. Asked once for each: some of the answers take a while.
    ours: HashMap<isize, bool>,
    /// What is open now, as last written down.
    now: Option<Vec<Spot>>,
    /// Windows with their places, for those that are on another virtual desktop.
    seen: HashMap<isize, Spot>,
    waiting: Option<(Opening, Instant)>,
    /// The question is open until then.
    pub asks: Option<Instant>,
    began: Option<Instant>,
    /// Until then apps from last time are still on their way, and what is open is not all of it.
    opening: Option<Instant>,
    /// What starts by itself with Windows: ids and files.
    alone: Vec<(String, String)>,
    /// What has just been started and has no window yet.
    started: Vec<(String, Instant)>,
    /// When the first window of each app came.
    first: HashMap<String, Instant>,
    /// Those of them that are looked at again.
    late: Vec<String>,
}

/// Names of the first apps, and how many more there are.
pub fn names(st: &State, spots: &[Spot]) -> String {
    let ids = missing(spots, &[]);
    let first: Vec<String> = ids.iter().take(2).map(|a| st.app_name(a)).collect();
    match ids.len().saturating_sub(2) {
        0 => first.join(", "),
        n => tr("{} and {} more").replacen("{}", &first.join(", "), 1).replacen("{}", &n.to_string(), 1),
    }
}
fn room(monitor: isize) -> Option<Rect> {
    taskbar::work_area(monitor).map(|(l, t, r, b)| rect(l as f32, t as f32, (r - l) as f32, (b - t) as f32))
}
/// The monitors with names that are the same after a restart.
fn screens() -> Vec<(isize, String)> {
    let key = |name: &str| winrust_common::bar_displays::monitor_key(&name.encode_utf16().chain([0]).collect::<Vec<_>>());
    util::monitors().into_iter().map(|m| (m.id, key(&m.name).unwrap_or(m.name))).collect()
}

impl App {
    /// After signing in, once: is there anything to ask about?
    pub fn reopen_begin(&mut self, last: Vec<Spot>) {
        if last.is_empty() || self.st.cfg.general.reopen == Reopen::Never {
            return self.reopen_settled();
        }
        self.re.began = Some(Instant::now());
        self.st.last = last;
        self.re.asks = Some(Instant::now() + ASK);
        let link = self.link.clone();
        util::thread("start list", move || link.send(Msg::StartList(crate::autostart::programs())));
        // By then the bar has its room, the apps are known and most of what starts by itself is there.
        self.after(Tick::Reopen, 10_000);
    }
    pub fn start_list(&mut self, v: Vec<(String, String)>) {
        self.re.alone = v;
    }
    /// Not again in this session. A bar that is started once more before that still asks.
    fn reopen_settled(&self) {
        if !self.run.trial && !self.run.hands_off {
            crate::autostart::mark("NovaReopen");
        }
    }
    /// `Tick::Reopen`.
    pub fn reopen_now(&mut self) {
        if !self.re.late.is_empty() {
            let late = std::mem::take(&mut self.re.late);
            let open = self.open_now();
            let gone = late.into_iter().filter(|a| !open.iter().any(|o| o.1 == *a)).collect();
            return self.start_all(gone);
        }
        if self.st.last.is_empty() || self.re.asks.is_none() {
            return;
        }
        if self.st.apps.is_empty() {
            return self.after(Tick::Reopen, 2000);
        }
        let open = self.open_now();
        let nothing = missing(&self.st.last, &open.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>()).is_empty();
        match self.st.cfg.general.reopen {
            Reopen::Never => {
                self.re.asks = None;
                self.reopen_settled();
            }
            // All of it is there already. Nothing is moved without an answer.
            Reopen::Ask if nothing => self.reopen(false),
            Reopen::Ask => {
                self.re.asks = Some(Instant::now() + ASK);
                self.ask_again();
            }
            Reopen::Always => self.reopen(true),
        }
    }
    /// The question takes the place of a message, and comes back when another one has taken its place.
    pub fn ask_again(&mut self) {
        let Some(until) = self.re.asks else { return };
        if until <= Instant::now() {
            self.re.asks = None;
            self.reopen_settled();
            return self.after(Tick::Snapshot, 0);
        }
        if self.st.last.is_empty() || self.waiting(Tick::Reopen) || self.st.toast.is_some() {
            return;
        }
        // Only those that are not there already.
        let open = self.open_now();
        let gone = missing(&self.st.last, &open.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>());
        let gone: Vec<Spot> = self.st.last.iter().filter(|s| gone.contains(&s.app)).cloned().collect();
        if gone.is_empty() {
            return self.reopen(false);
        }
        let (title, body) = (tr("Open the apps from last time?"), names(&self.st, &gone));
        let n = notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: title.into(), body: body.clone(), at: util::now(), face: None, link: None };
        self.st.toast = Some(Toast { note: n, until, to: To::Reopen });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES | topic::PILL;
    }
    /// The answer.
    pub fn reopen(&mut self, yes: bool) {
        self.re.asks = None;
        // After a yes only once they are all there, see `snapshot`.
        if !yes {
            self.reopen_settled();
        }
        if self.st.toast.as_ref().is_some_and(|t| t.to == To::Reopen) {
            self.st.toast = None;
        }
        if yes {
            let spots = std::mem::take(&mut self.st.last);
            // Later, from the settings, whatever starts by itself has long done so.
            let fresh = self.re.began.is_some_and(|t| t.elapsed() < Duration::from_millis(LATE + 10_000));
            self.re.opening = Some(Instant::now() + Duration::from_millis(LATE + 20_000));
            self.open_spots(&spots, fresh);
        }
        self.after(Tick::Snapshot, 5000);
        self.dirty |= topic::NOTES | topic::PILL | topic::VIEW;
    }

    /// Every window with its app, in the order they came.
    fn open_now(&self) -> Vec<(isize, String)> {
        self.st.came.iter().filter_map(|h| Some((*h, self.st.owner.get(h)?.clone()))).collect()
    }
    /// Open these apps, and put their windows where they belong: those that are open now, and those that come.
    /// Returns the windows that were there and are to be seen, the maximised ones first.
    fn open_spots(&mut self, spots: &[Spot], signed_in: bool) -> Vec<isize> {
        let mut open = self.open_now();
        open.extend(self.re.seen.iter().filter(|(h, _)| !self.st.owner.contains_key(h) && wins::elsewhere(**h)).map(|(h, s)| (*h, s.app.clone())));
        self.re.first.retain(|a, _| !spots.iter().any(|s| s.app == *a));
        let mut next = Opening::new(spots);
        let mut until = Instant::now() + PLACES + Duration::from_millis(if signed_in { LATE } else { 0 });
        if let Some((old, t)) = self.re.waiting.take().filter(|w| w.1 > Instant::now()) {
            next.keep(old, &open.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>());
            until = until.max(t);
        }
        self.re.waiting = Some((next, until));
        let up = self.to_their_places();
        let apps: Vec<(&str, &str)> = self.st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let alone: Vec<&str> = self.re.alone.iter().filter_map(|(aumid, exe)| smooth_core::tasks::match_app(aumid, exe, &apps)).map(|i| apps[i].0).collect();
        let game = |id: &str| crate::app::known_game(&self.st.cfg, &apps.iter().find(|a| a.0 == id).map_or(id, |a| a.1).to_lowercase());
        let (late, now): (Vec<_>, Vec<_>) = missing(spots, &open.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>())
            .into_iter().filter(|a| !game(a)).partition(|a| signed_in && alone.contains(&a.as_str()));
        if !late.is_empty() {
            self.re.late = late;
            self.later(Tick::Reopen, LATE);
        }
        self.start_all(now);
        up
    }
    fn start_all(&mut self, mut apps: Vec<String>) {
        // Asked for twice before its window is there, an app is still started once.
        self.re.started.retain(|s| s.1.elapsed() < Duration::from_secs(15));
        apps.retain(|a| !self.re.started.iter().any(|s| s.0 == *a));
        self.re.started.extend(apps.iter().map(|a| (a.clone(), Instant::now())));
        for (n, id) in apps.into_iter().enumerate() {
            self.starts(&id);
            // One after the other, each on its own: a question of Windows about one does not hold up the rest.
            util::thread("reopen", move || {
                std::thread::sleep(Duration::from_millis(150 * n as u64));
                os::apps::launch(&id, false);
            });
        }
    }
    /// The windows have changed: is one of them waited for?
    pub fn to_their_places(&mut self) -> Vec<isize> {
        let Some((mut opening, until)) = self.re.waiting.take() else { return vec![] };
        if until <= Instant::now() {
            return vec![];
        }
        let open = self.open_now();
        let found = opening.take(&open.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>());
        self.re.waiting = Some((opening, until));
        if found.is_empty() {
            return vec![];
        }
        let all = screens();
        let mut up = vec![];
        for (h, spot) in found {
            self.re.started.retain(|s| s.0 != spot.app);
            // A game is never touched, nor what fills the screen on purpose.
            let game = self.st.wins.iter().find(|w| w.hwnd == h).is_some_and(|w| crate::app::known_game(&self.st.cfg, &w.exe.to_lowercase()));
            if game || wins::fullscreen(h).is_some() || wins::fullscreen_hidden(h) {
                continue;
            }
            // An app brings back its other windows at once or not at all. One that comes later was opened by hand.
            let first = *self.re.first.entry(spot.app.clone()).or_insert_with(Instant::now);
            if first.elapsed() > Duration::from_secs(8) && open.iter().any(|o| o.0 != h && o.1 == spot.app) {
                continue;
            }
            let own = all.iter().find(|s| s.1 == spot.screen);
            // The first is the main one.
            let Some(room) = own.or(all.first()).and_then(|s| room(s.0)) else { continue };
            wins::put(h, spot.on(room, own.is_some()), spot.max);
            if spot.min {
                wins::minimize(h);
            } else {
                up.push((!spot.max, h));
            }
        }
        up.sort_by_key(|u| u.0);
        up.into_iter().map(|u| u.1).collect()
    }

    /// What is open now and may be opened again. Not ours, no games, nothing with more rights, and only what is in the list of apps
    /// or pinned: an installer is in neither.
    fn spots_now(&mut self) -> Vec<Spot> {
        // With UAC off every program has all rights, and so have we.
        let us = winrust_common::proc::elevated();
        let all = screens();
        self.re.ours.retain(|h, _| self.st.owner.contains_key(h));
        let mut out = vec![];
        for (h, id) in self.open_now() {
            let Some(w) = self.st.wins.iter().find(|w| w.hwnd == h) else { continue };
            // These may change while the window is there; the rest does not.
            let st = &self.st;
            let known = id == smooth_core::tasks::EXPLORER || st.apps.iter().any(|a| a.id == id) || st.pins().contains(&id) || st.shortcuts.iter().any(|s| s.file == id);
            if !known || id.starts_with("steam:") || crate::app::known_game(&st.cfg, &w.exe.to_lowercase()) {
                continue;
            }
            if !*self.re.ours.entry(h).or_insert_with(|| !crate::parts::window(h, &w.exe) && (us || !wins::elevated(w.pid))) {
                continue;
            }
            let Some((seen, max)) = wins::place(h) else { continue };
            let on = util::monitor_at(seen.cx() as i32, seen.cy() as i32);
            let (Some(room), Some(screen)) = (room(on), all.iter().find(|s| s.0 == on)) else { continue };
            let spot = Spot::of(&id, &screen.1, seen, room, max, w.minimized);
            self.re.seen.insert(h, spot.clone());
            out.push(spot);
        }
        let here = &self.st.owner;
        self.re.seen.retain(|h, _| here.contains_key(h) || wins::elsewhere(*h));
        let mut away: Vec<_> = self.re.seen.iter().filter(|(h, _)| !here.contains_key(h)).collect();
        away.sort_by_key(|x| *x.0);
        out.extend(away.into_iter().map(|x| x.1.clone()));
        out
    }
    /// `Tick::Snapshot`, some seconds after the windows have changed, and before the session ends by our hand.
    pub fn snapshot(&mut self) {
        // What was open last time stays written down until that is settled. While Windows ends the session the windows go one by one.
        let settled = self.re.asks.is_none() && !crate::wrapper::ending();
        if self.run.trial || self.run.hands_off || !settled || self.st.cfg.general.reopen == Reopen::Never || self.st.apps.is_empty() {
            return;
        }
        if let Some(t) = self.re.opening {
            if t > Instant::now() {
                return self.after(Tick::Snapshot, t.saturating_duration_since(Instant::now()).as_millis() as u64 + 50);
            }
            self.re.opening = None;
            self.reopen_settled();
        }
        let now = self.spots_now();
        if self.re.now.as_ref() != Some(&now) {
            self.re.now = Some(now);
            self.unsaved.session = true;
            self.after(Tick::Save, 10_000);
        }
    }
    pub fn session_spots(&self) -> &[Spot] {
        self.re.now.as_deref().unwrap_or_default()
    }
    /// Nothing is to be remembered any more.
    pub fn reopen_forget(&mut self) {
        self.reopen(false);
        self.st.last.clear();
        self.re.now = None;
        self.re.opening = None;
        self.unsaved.session = false;
        let _ = std::fs::remove_file(crate::app::file("session.json"));
    }

    // Workspaces.

    pub fn save_workspace(&mut self) {
        // Leaving a field writes its name down, so that comes first.
        self.set_field(None);
        let spots = self.spots_now();
        if spots.is_empty() || self.st.spaces.len() >= WORKSPACES {
            return self.say(tr("Nothing to save"), tr("Open the apps first, then save them"));
        }
        let name = |n: usize| format!("{} {n}", tr("Workspace"));
        let n = (1..).find(|n| !self.st.spaces.iter().any(|w| w.name == name(*n))).unwrap_or(1);
        self.st.spaces.push(Workspace { name: name(n), spots });
        self.workspaces_changed();
    }
    pub fn open_workspace(&mut self, n: usize) {
        let Some(w) = self.st.spaces.get(n).cloned() else { return };
        self.close(true);
        // Those that are open already come up from behind the others.
        for h in self.open_spots(&w.spots, false) {
            wins::front(h);
        }
    }
    pub fn delete_workspace(&mut self, n: usize) {
        // Leaving a field writes its name down, so that comes first.
        self.set_field(None);
        if n < self.st.spaces.len() {
            self.st.spaces.remove(n);
            self.workspaces_changed();
        }
    }
    pub fn name_workspace(&mut self, n: usize, name: &str) {
        let name: String = name.chars().take(40).collect();
        if let Some(w) = self.st.spaces.get_mut(n).filter(|w| !name.is_empty() && w.name != name) {
            w.name = name;
            self.workspaces_changed();
        } else {
            self.workspace_drafts();
        }
    }
    fn workspaces_changed(&mut self) {
        self.unsaved.spaces = true;
        self.after(Tick::Save, 400);
        self.workspace_drafts();
        self.take_keys();
        self.dirty |= topic::VIEW;
    }
    /// What the fields for the names say.
    pub fn workspace_drafts(&mut self) {
        for (n, w) in self.st.spaces.iter().enumerate() {
            self.st.drafts.insert(Field::Workspace(n as u8), TextBox::new(&w.name));
        }
    }
}
