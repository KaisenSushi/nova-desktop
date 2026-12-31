//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    /// Windows asks for permission, and what has to be done takes a moment.
    fn permanent(&mut self, on: bool) {
        self.st.permanent.busy = true;
        self.dirty |= topic::VIEW;
        let link = self.link.clone();
        util::thread("permanent", move || {
            use crate::permanent::{ask, back, Outcome};
            // The way back needs no question, as long as its task is there.
            let result = if !on && back() { Outcome::Done } else { ask(on) };
            if on && matches!(result, Outcome::Done) { rust_explorer::capture_windows_layout(); }
            link.send(crate::jobs::Msg::Permanent(result));
        });
    }
    pub fn permanent_done(&mut self, done: crate::permanent::Outcome) {
        let p = &mut self.st.permanent;
        (p.on, p.busy, p.later) = (crate::permanent::chosen(), false, false);
        self.st.autostart = crate::install::autostart();
        self.dirty |= topic::VIEW;
        if done != crate::permanent::Outcome::Done {
            self.say(tr("Permanent mode"), done.text());
        }
        // The question of Windows has closed the settings. What comes next stands there.
        if !matches!(self.panel(), Some(What::Settings(_))) {
            self.open(What::Settings(Page::General), None, None);
        }
        // What the bar takes only for as long as it runs may have been undone with the rest.
        self.take_over();
    }
    /// A group may be gone, and its panel with it.
    fn no_group(&mut self) {
        self.dirty |= topic::APPS;
        if matches!(self.panel(), Some(What::Group(id)) if !self.st.cfg.bar.groups.contains_key(id)) {
            self.close(true);
        }
    }
    pub fn show_desktop(&mut self) {
        self.close(false);
        if self.st.permanent.active {
            util::thread("desktop", winrust_common::desktop::toggle);
        } else if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(Menu::Power)) if self.st.cfg.general.power_screen => self.open(What::Power, Some(at.monitor), None),
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(_)) && self.panel().is_some() {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    // Start opens in the middle of its block, everything else above its button.
                    let from = (panel_owner(&w).is_some() && w != What::Start || matches!(w, What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor, matches!(at.slot, Slot::Bar(_))),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            // Windows has its Run window among the apps.
            Act::Launch(id) if id == "Microsoft.Windows.Shell.RunDialog" && self.st.cfg.general.own_run => {
                self.learn(&format!("app:{id}"), None);
                self.act(Act::RunBox, at)
            }
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::GroupApps(with, id) => {
                // An app that is in a group stays there when it is closed.
                let mut pins = self.st.pins().to_vec();
                for a in [&with, &id] {
                    if !smooth_core::config::Bar::is_group(a) && !pins.contains(a) {
                        pins.push(a.clone());
                    }
                }
                self.set(|c| {
                    c.bar.pins = Some(pins);
                    c.bar.join(&with, &id);
                });
                self.windows();
                self.dirty |= topic::APPS;
            }
            Act::LeaveGroup(id) => {
                self.set(|c| c.bar.leave(&id));
                self.no_group();
            }
            Act::Ungroup(id) => {
                self.set(|c| drop(c.bar.groups.remove(&id)));
                self.no_group();
            }
            Act::Mic => {
                if let Some(off) = &mut self.st.sound.mic {
                    *off = !*off;
                    let _ = self.to.audio.send(audio::Cmd::MicOff(*off));
                    self.dirty |= topic::SOUND;
                }
            }
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| {
                    c.bar.pins = Some(v);
                    c.bar.leave(&id);
                });
                self.no_group();
            }
            Act::RemoveFolder(name) => {
                self.st.folder_view = None;
                self.st.folder_edit = None;
                self.set(|c| crate::views::start::ungroup(&mut c.bar, &name));
                self.set_field(Some(Field::Search));
                self.dirty |= topic::VIEW;
            }
            Act::ViewFolder(name) => {
                self.st.folder_view = name;
                self.dirty |= topic::VIEW;
            }
            Act::AllApps(on) => {
                self.st.all_apps = on;
                self.dirty |= topic::VIEW;
            }
            Act::Reopen(yes) => self.reopen(yes),
            Act::SaveWorkspace => self.save_workspace(),
            Act::OpenWorkspace(n) => self.open_workspace(n),
            Act::DeleteWorkspace(n) => self.delete_workspace(n),
            Act::GroupPin(id, name) => {
                if self.panel() != Some(&What::Start) { self.open(What::Start, None, None); }
                self.st.drafts.remove(&Field::Search);
                self.st.folder_view = None;
                self.st.all_apps = false;
                self.st.folder_edit = None;
                if let Some(name) = name {
                    self.set(|c| {
                        if name.is_empty() { c.bar.start_folders.remove(&id); }
                        else { c.bar.start_folders.insert(id, name); }
                    });
                    self.set_field(Some(Field::Search));
                } else {
                    self.st.folder_edit = Some(id);
                    self.st.drafts.remove(&Field::Folder);
                    self.set_field(Some(Field::Folder));
                }
                self.dirty |= topic::VIEW;
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id.clone());
                }
                self.st.folder_view = None;
                self.set(|c| {
                    if !on { c.bar.start_folders.remove(&id); }
                    c.bar.start_pins = Some(v);
                });
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChoosePlace => {
                self.close(false);
                jobs::choose_place(&self.link);
            }
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    self.genie_window(h, at.monitor, wins::close);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            // It has ended by itself, and the number may be that of another one by now.
            Act::EndProcess(pid) if !self.st.tray.iter().any(|t| tray::owner_pid(t) == pid) => {}
            Act::EndProcess(pid) => {
                if wins::end_task(pid) {
                } else if !wins::is_shell(pid) && wins::elevated(pid) {
                    // It runs as administrator, so Windows asks first.
                    util::thread("end", move || {
                        util::run(&util::expand(r"%SystemRoot%\System32\taskkill.exe"), &format!("/F /PID {pid}"), true);
                    });
                } else {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::CloseWindow(h) => {
                self.genie_window(h, at.monitor, wins::close);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::OpenPlayer => self.open_player(),
            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::TimerPick(by) if self.st.focus_set => {
                self.set(|c| c.home.focus_minutes += by.signum());
                self.dirty |= topic::TIMER;
            }
            Act::FocusLength => {
                self.st.focus_set = !self.st.focus_set;
                self.dirty |= topic::TIMER | topic::VIEW;
            }
            Act::TimerPick(by) => {
                self.st.timer_pick = (self.st.timer_pick + by).clamp(1, 24 * 3600 - 1);
                self.dirty |= topic::TIMER;
            }
            Act::TimerExact => {
                self.st.timer_exact = !self.st.timer_exact;
                self.dirty |= topic::TIMER | topic::VIEW;
            }
            Act::TimerUnit(_) => {}
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                self.st.selected = i;
                self.choose_result(false, at);
            }

            Act::Session(s) => {
                self.close(false);
                if !matches!(s, Session::Lock | Session::Sleep) {
                    self.snapshot();
                }
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                    Session::Firmware => util::session::firmware(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            // Its program can only be opened; see `stand_in`.
            Act::Tray(i) if self.st.tray.get(i).is_some_and(|t| t.stand_in.is_some()) => {
                if let Some(exe) = self.st.tray[i].stand_in.clone() {
                    self.close(false);
                    util::thread("open", move || {
                        util::open(&exe);
                    });
                }
            }
            Act::TrayMenu(i) if self.st.tray.get(i).is_some_and(|t| t.stand_in.is_some()) => {
                let t = &self.st.tray[i];
                let pid = tray::owner_pid(t);
                let menu = Menu::Tray((pid != 0).then_some(pid), t.pin_key.clone());
                self.act(Act::Open(What::Menu(menu)), at);
            }
            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Files => {
                self.expect();
                self.close(false);
                let own = self.st.general().own_files;
                util::thread("open", move || crate::parts::open(own));
            }
            Act::Run(line, false) if line == crate::tools::RUN && self.st.cfg.general.own_run => self.act(Act::RunBox, at),
            Act::MorePreviews(by) => self.more_previews(by),
            Act::RunBox => {
                // The keyboard goes back to the same window as before.
                let before = self.before;
                self.run_next = true;
                self.close(false);
                self.before = before;
                self.open(What::Find, Some(self.here()), None);
            }
            Act::Forget => {
                self.st.learned = Default::default();
                self.unsaved.learned = true;
                self.after(Tick::Save, 0);
                self.dirty |= topic::VIEW;
            }
            Act::Run(line, admin) => {
                let keep = self.st.run_box && self.panel() == Some(&What::Find) && !smooth_core::learned::secret(&line);
                self.expect();
                self.close(false);
                let link = self.link.clone();
                util::thread("run", move || {
                    if !crate::tools::run(&line, admin) {
                        link.send(crate::jobs::Msg::NoSuch(line));
                    } else if keep {
                        link.send(crate::jobs::Msg::Ran(line));
                    }
                });
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let own = self.st.general().own_files;
                let shot = u.starts_with("ms-screenclip:");
                if shot && self.st.general().smooth_snip { self.later(Tick::Snip, 350); return; }
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    if !(own && crate::parts::folder(&u)) {
                        util::open(&u);
                    }
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                let own = self.st.general().own_files;
                util::thread("open", move || if own { crate::parts::reveal(&p) } else { util::reveal(&p) });
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => {
                self.leave_colour();
                self.set(|c| f(c))
            }
            Act::Corners(to) => {
                self.st.corners.1 = to;
                self.dirty |= topic::VIEW;
            }
            Act::CornersApply => crate::corners::apply(self.st.corners.1, self.run.trial),
            Act::DarkTools(to) => {
                if let Some(look) = to {
                    self.set(|c| c.look.old_tools = look);
                }
                if to.is_some() != self.st.dark_tools || to.is_some() && !crate::dark::current() {
                    let link = self.link.clone();
                    util::thread("dark", move || link.send(jobs::Msg::DarkTools(crate::dark::ask(to.is_some()))));
                }
            }
            Act::Permanent(_) if self.st.permanent.busy => {}
            Act::Permanent(on) => self.permanent(on),
            Act::Setting(p) => {
                self.st.drafts.remove(&Field::Settings);
                self.set_field(None);
                let page = What::Settings(p.page);
                self.st.sought = Some(p);
                self.cancel(Tick::Found);
                if self.panel() != Some(&page) {
                    self.act(Act::Open(page), at);
                }
                self.dirty |= topic::VIEW | topic::EDIT;
                // Once it is there.
                self.later(Tick::Sought, 60);
            }
            Act::RenewDesktop => {
                self.st.toast = None;
                if self.st.desk_old && !self.st.desk_busy {
                    self.st.desk_busy = true;
                    crate::renew::start(&self.link);
                }
                self.dirty |= topic::VIEW | topic::NOTES;
            }
            Act::PermanentLater => {
                self.st.permanent.later = true;
                self.dirty |= topic::VIEW;
            }
            Act::Autostart(_) if self.st.permanent.fixed() => {}
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Clean => {
                if self.st.freed != Some(None) {
                    self.st.freed = Some(None);
                    self.dirty |= topic::STATS;
                    let link = self.link.clone();
                    util::thread("clean", move || link.send(crate::jobs::Msg::Freed(smooth_platform::spare::clear())));
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Update => self.update_now(),
            Act::Quit if self.st.permanent.fixed() => {}
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    pub(crate) fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    pub(crate) fn genie_window(&self, h: isize, monitor: isize, action: fn(isize)) {
        if self.st.cfg.look.genie && !self.motion.reduced && wins::foreground() == h {
            if let Some(screen) = self.screen(monitor) {
                if let Some(rect) = screen.island(Island::Apps).or_else(|| screen.island(Island::Pill)) {
                    let x = screen.m.x + (rect.cx() * screen.scale).round() as i32;
                    let y = screen.m.y + (rect.cy() * screen.scale).round() as i32;
                    return winrust_common::xfade::genie(h, (x, y), move || action(h));
                }
            }
        }
        action(h);
    }

    /// `clicked`: on the bar of that monitor, not chosen with a key.
    fn app(&mut self, id: &str, monitor: isize, clicked: bool) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let game = self.is_game(id);
        let last = self.brought.as_ref().filter(|b| b.id == id).map(|b| (b.at.elapsed(), b.waits));
        let now = |waits| Some(crate::app::Brought { id: id.to_string(), at: Instant::now(), waits });
        let Some(first) = w.first().copied() else {
            // Another click while it is still coming would start it twice.
            if last.is_some_and(|(t, waits)| waits && t < Duration::from_millis(if game { 15_000 } else { 1500 })) {
                return self.poke(id, Poke::Hop(crate::surface::LEAP));
            }
            self.brought = now(true);
            return self.launch(id.to_string(), false);
        };
        let since = last.filter(|l| !l.1).map(|l| l.0);
        // The game itself, not its launcher, which is in front of it once it has minimised itself.
        let mut full = w.iter().copied().filter(|h| game && (wins::fullscreen(*h).is_some() || wins::fullscreen_hidden(*h)));
        if let (Some(h), None) = (full.next(), full.next()) {
            if w.len() > 1 && (h != self.st.active || away || since.is_some_and(|t| t < Duration::from_secs(3))) {
                self.close(false);
                self.brought = now(false);
                self.poke(id, Poke::Hop(STEP));
                return wins::activate(h);
            }
        }
        if w.len() == 1 && front.is_some() && !away {
            let live = wins::root_owner(wins::foreground()) == first;
            match crate::app::again(since, tray::double_click_time(), game, clicked && wins::fullscreen(first) == Some(monitor), live) {
                crate::app::Again::Nothing => return,
                crate::app::Again::Bring => {
                    self.close(false);
                    return wins::activate(first);
                }
                crate::app::Again::PutAway => {}
            }
        } else if w.len() == 1 && since.is_some_and(|t| t < tray::double_click_time()) {
            // The second half of a double click: it is on its way.
            return;
        }
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                self.genie_window(w[i], monitor, wins::minimize);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.brought = now(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    /// Bring forward the window that the music or film comes from.
    fn open_player(&mut self) {
        let Some(t) = &self.st.track else { return };
        let (source, title) = (t.app.clone(), t.title.clone());
        let windows = self.st.wins.iter().filter_map(|w| Some((self.st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
        let owner = smooth_core::tasks::media_owner(&source, windows).map(str::to_string);
        // A browser names the window after its page, which tells several of its windows apart.
        let named = self.st.wins.iter().find(|w| !title.is_empty() && w.title.contains(&title) && owner.as_ref().is_none_or(|o| self.st.owner.get(&w.hwnd) == Some(o)));
        if let Some(w) = named.map(|w| w.hwnd) {
            self.close(false);
            wins::activate(w);
        } else if let Some(id) = owner.or_else(|| self.st.app(&source).map(|_| source.clone())).or_else(|| self.st.program(&source)) {
            self.show(&id);
        } else {
            // Its window is closed, and it is no app of Start: started again, a program shows its window.
            self.expect();
            self.close(false);
            let known = self.st.player_files.get(&source).cloned();
            util::thread("open", move || {
                let file = smooth_platform::stats::running(&source).or(known.filter(|f| std::path::Path::new(f).exists()));
                match file {
                    Some(f) => util::open(&f),
                    None => !source.to_lowercase().ends_with(".exe") && apps::launch(&source, false),
                };
            });
        }
    }
    /// Open what is chosen among the results, and remember that.
    pub fn choose_result(&mut self, admin: bool, at: At) {
        let Some(h) = self.st.results.get(self.st.selected).cloned() else { return };
        if crate::views::start::is_sum(&h) {
            let one = (h.sub.clone(), h.title.clone());
            self.st.sums.retain(|s| *s != one);
            self.st.sums.insert(0, one);
            self.st.sums.truncate(3);
        }
        // A line of the Run window is remembered when it has worked.
        if let Some(what) = crate::search::key(&h).filter(|k| !k.starts_with("run:")) {
            let q = self.st.draft(Field::Search).to_string();
            // Launching an app counts by itself.
            if matches!(h.act, Act::Launch(_)) {
                if self.st.cfg.search.learn {
                    self.st.learned.picked(&q, &what, util::now());
                }
            } else {
                self.learn(&what, Some(&q));
            }
        }
        let act = h.more.iter().find(|m| admin && matches!(m.2, Act::Admin(_) | Act::Run(_, true))).map(|m| m.2.clone());
        self.act(act.unwrap_or(h.act), at);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.learn(&format!("app:{id}"), None);
        self.expect_app(Some(&id));
        self.close(false);
        self.starts(&id);
        // One of ours that was chosen among the apps is meant, whatever the keys do.
        let ours = id == crate::parts::ID || !admin && id == smooth_core::tasks::EXPLORER && self.st.general().own_files;
        util::thread("launch", move || {
            if ours {
                crate::parts::open(true);
            } else {
                apps::launch(&id, admin);
            }
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if matches!(self.panel(), Some(What::Start | What::Find)) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Its menu or window gets the keyboard now, and these would stay open behind it.
        if matches!(self.panel(), Some(What::Start | What::Home | What::Day | What::Player | What::Clips)) {
            self.close(false);
        }
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            let pid = tray::owner_pid(&t);
            let (front, seen) = (wins::foreground(), wins::seen_of(pid));
            if !tray::click(&t, c, x, y, RECT { left, top, right, bottom }) && !self.run.hands_off {
                return self.own_tray_menu(pid, t.pin_key.clone(), at);
            }
            if c == tray::Click::Right && pid != 0 && !self.run.hands_off {
                self.asked_tray = Some(crate::app::Asked { pid, icon: t.clone(), at, front, seen });
                self.later(Tick::TrayQuiet, 900);
            }
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Folder => {
                let name: String = self.st.draft(f).trim().chars().take(40).collect();
                if !name.is_empty() {
                    if let Some(id) = self.st.folder_edit.take() {
                        self.set(|c| { c.bar.start_folders.insert(id, name); });
                    }
                    self.set_field(Some(Field::Search));
                    self.dirty |= topic::VIEW;
                }
            }
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Settings => {
                if let Some(p) = settings_found(&self.st.rows, &text).first().map(|r| r.1.place.clone()) {
                    let at = self.keyboard();
                    self.act(Act::Setting(p), at);
                }
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Hide => {
                clear(self);
                self.set_field(None);
                if !text.is_empty() {
                    self.set(|c| {
                        if !c.search.hide.contains(&text) {
                            c.search.hide.push(text)
                        }
                    });
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Name | Field::Font | Field::Github | Field::Greeting | Field::Workspace(_) | Field::Colour(_) => self.set_field(None),
        }
    }
    /// What was typed belongs to the theme it was typed for.
    pub fn leave_colour(&mut self) {
        if matches!(self.st.field, Some(Field::Colour(_))) {
            self.set_field(None);
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Greeting => self.set(|c| c.bar.text = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Workspace(n) => self.name_workspace(n as usize, &t),
            Field::Colour(p) => {
                let (dark, now) = (self.st.cfg.look.dark(self.st.look.dark), self.st.cfg.look.paint(p, (self.st.look.dark, self.st.look.accent), self.st.accent));
                match smooth_core::color::Color::parse(&t) {
                    // Only looked at: it goes on following the wallpaper.
                    Some(c) if c.hex() == now.hex() => {}
                    Some(c) => self.set(|s| *s.look.paint_mut(p, dark) = c.hex()),
                    None if t.is_empty() => self.set(|s| s.look.paint_mut(p, dark).clear()),
                    None => self.say(tr("That is not a colour"), tr("Write it like #1e90ff")),
                }
                self.colour_drafts();
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
