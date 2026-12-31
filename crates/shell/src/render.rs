//! Draws any view into a file, without touching the screen: `smooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{Bitmap, Gfx, Painter};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Agents, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::ics::Event;
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [en|pl|ru|…] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb]`
/// With an accent the picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        smooth_core::i18n::set_language(args.iter().find(|a| smooth_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
        let gfx = Gfx::new()?;
        gfx.shared.set_locale(smooth_core::i18n::tag());
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        let name = args.first().map_or("bar", |s| s.as_str());
        if name=="snip" {
            let (w,h)=((543.*scale).round() as u32,(76.*scale).round() as u32);
            let bgra=gfx.offscreen(w,h,scale,|p|crate::snip::draw(p,&st.pal,None,0.,if has("hover") { 1 } else { 0 }))?;
            return os::image::save_png(std::path::Path::new(args.get(1).map_or("out.png",String::as_str)),&Pixels{w,h,bgra});
        }
        if name == "app-icons" {
            // The apps of this computer in every style.
            use smooth_core::{config::Icons, tile::Tile};
            let apps: Vec<String> = os::apps::installed().into_iter().map(|a| a.id).filter(|id| crate::tools::sign(id).is_none()).take(64).collect();
            let (w, h) = ((16.0 * 62.0 * scale) as u32, (apps.len().div_ceil(16) as f32 * 4.0 * 62.0 * scale) as u32);
            let rows: Vec<Vec<_>> = Icons::ALL.iter().map(|i| {
                crate::icons::set_tile(Tile::new(*i, &st.pal));
                apps.iter().map(|id| crate::icons::load(id, None).map(|p| Bitmap::new(p.w, p.h, p.bgra))).collect()
            }).collect();
            let bgra = gfx.offscreen(w, h, scale, |p| {
                p.fill_gradient(p.area(), 0.0, &[(0.0, if st.pal.dark { rgb(0x18324a) } else { rgb(0xbfd4e6) }), (1.0, if st.pal.dark { rgb(0x050608) } else { rgb(0xf4e6da) })], true);
                for (style, row) in rows.iter().enumerate() {
                    for (n, b) in row.iter().enumerate() {
                        let r = rect((n % 16) as f32 * 62.0 + 11.0, ((n / 16 * 4 + style) as f32) * 62.0 + 11.0, 40.0, 40.0);
                        if let Some(b) = b {
                            p.image_fit(b, r, 1.0);
                        }
                    }
                }
            })?;
            return os::image::save_png(std::path::Path::new(args.get(1).map_or("out.png", String::as_str)), &Pixels { w, h, bgra });
        }
        if name == "draw-live" {
            // The window itself, for tests on a desktop of its own.
            let (Some(p), Some(m)) = (val("picture").and_then(|p| os::image::load(p, 0).ok()), os::util::monitors().into_iter().next()) else { return Ok(()) };
            if let Some(r) = crate::draw::prepare(&gfx, &st.pal, &m) {
                r.open(p.w as usize, p.h as usize, p.bgra);
            }
            return Ok(());
        }
        if name == "draw" {
            let (w, h) = crate::draw::sample_size();
            let (w, h) = ((w * scale) as u32, (h * scale) as u32);
            let bgra = gfx.offscreen(w, h, scale, |p| crate::draw::sample(p, &st.pal))?;
            return os::image::save_png(std::path::Path::new(args.get(1).map_or("out.png", String::as_str)), &Pixels { w, h, bgra });
        }
        if name == "icons" {
            // All of Nova's own, large and as small as they get.
            let all: Vec<char> = ('\u{E000}'..='\u{F8FF}').chain('\u{F0001}'..='\u{F0010}').filter(|c| smooth_core::icons::icon(*c).is_some()).collect();
            let (w, h) = ((14.0 * 76.0 * scale) as u32, (all.len().div_ceil(14) as f32 * 62.0 * scale) as u32);
            let bgra = gfx.offscreen(w, h, scale, |p| {
                p.fill(smooth_core::rect(0.0, 0.0, 2000.0, 2000.0), 0.0, st.pal.solid);
                p.highlight(st.pal.text, st.pal.accent);
                for (i, c) in all.iter().enumerate() {
                    let r = smooth_core::rect((i % 14) as f32 * 76.0, (i / 14) as f32 * 62.0, 76.0, 62.0);
                    p.icon(*c, smooth_core::rect(r.x + 6.0, r.y + 11.0, 40.0, 40.0), 40.0, st.pal.text);
                    p.icon(*c, smooth_core::rect(r.x + 54.0, r.y + 23.0, 16.0, 16.0), 16.0, st.pal.text);
                }
            })?;
            return os::image::save_png(std::path::Path::new(args.get(1).map_or("out.png", String::as_str)), &Pixels { w, h, bgra });
        }
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && smooth_core::i18n::find(a).is_none() && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            gfx.shared.cut();
            let (w, h, px) = paint(&gfx, &st, &list, scale, name == "bar-joined")?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        for s in gfx.shared.cut() {
            eprintln!("does not fit: {s}");
        }
        Ok(())
    }
}

/// Programs in the notification area, some of them pinned.
fn tray(st: &mut State, pins: usize) {
    for (id, label) in [
        ("Microsoft.Windows.Explorer", "Explorer"),
        (r"C:\Windows\System32\notepad.exe", "Notepad"),
        (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
        ("MSEdge", "Microsoft Edge"),
        (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
        (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
    ] {
        let Some(p) = crate::icons::load(id, None) else { continue };
        let i = st.tray.len();
        st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
        let mut icon = os::tray::Icon::default();
        icon.tip = label.into();
        icon.pin_key = id.into();
        icon.image = Some(Arc::new(p));
        st.tray.push(icon);
        if matches!(i, 0 | 2 | 3) && st.cfg.bar.tray_pins.len() < pins {
            st.cfg.bar.toggle_tray_pin(id);
        }
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    if name.contains("group") {
        let some: Vec<String> = st.tasks.iter().skip(1).take(3).map(|t| t.id.clone()).collect();
        st.cfg.bar.groups.insert("group:1".into(), some);
    }
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        // As it comes, or with everything there is on it.
        "bar" | "bar-joined" | "bar-group" => {
            st.cfg.bar = smooth_core::config::Bar { tray_pins: std::mem::take(&mut st.cfg.bar.tray_pins), groups: std::mem::take(&mut st.cfg.bar.groups), ..Default::default() };
            tray(st, 1);
            return Some(vec![]);
        }
        "bar-full" => {
            tray(st, 3);
            return Some(vec![]);
        }
        "home" => What::Home,
        "home-exact" => {
            (st.timer, st.timer_exact) = (None, true);
            What::Home
        }
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        "notes" => {
            st.tab = Tab::Notes;
            What::Home
        }
        "start" => What::Start,
        "find" => {
            st.field = Some(Field::Search);
            What::Find
        }
        "find-results" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Find
        }
        "settings-workspaces" => {
            st.last = spots();
            st.spaces = ["Work", "Evening"].map(|n| smooth_core::reopen::Workspace { name: n.into(), spots: spots() }).into();
            for (n, w) in st.spaces.iter().enumerate() {
                st.drafts.insert(Field::Workspace(n as u8), TextBox::new(&w.name));
            }
            What::Settings(Page::General)
        }
        "start-sakura" => {
            st.cfg.look.black.glass = "#28111c".into();
            st.cfg.look.accent = "#ffa6c4".into();
            st.pal = st.cfg.look.palette((true, None), st.accent);
            What::Start
        }
        "start-all" => {
            st.all_apps = true;
            What::Start
        }
        "search-sum" => {
            st.sums = vec![("1299*0.8".into(), "1039.2".into()), ("60*24*7".into(), "10080".into())];
            st.drafts.insert(Field::Search, TextBox::new("15% of 249"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "15% of 249");
            st.selected = 0;
            What::Start
        }
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "code" => What::Code,
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "switcher" => What::Switcher,
        "switcher-cards" => {
            st.cfg.general.switcher = smooth_core::config::Switcher::Cards;
            What::Switcher
        }
        "switcher-compact" => {
            st.cfg.general.switcher = smooth_core::config::Switcher::Compact;
            What::Switcher
        }
        "power-screen" => What::Power,
        "windows" => What::Windows("Notes".into()),
        "group" => What::Group("group:1".into()),
        "menu-group" => What::Menu(Menu::Group("group:1".into())),
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player { key: 1, app: id.into(), playing: name == "media-preview", can_play_pause: true, can_prev: true, can_next: true });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights – The Quiet Hours".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: true, monitor: 1 });
            What::Windows(id.into())
        }
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "quick-display" => { st.screens.clear(); What::Quick(Quick::Main) },
        "tray-quick" | "tray-pins" | "tray-bar" => {
            tray(st, 3);
            match name {
                "tray-bar" => {
                    for i in [Island::Wallpaper, Island::Github] {
                        st.cfg.bar.remove(i);
                    }
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                "tray-quick" => What::Quick(Quick::Main),
                _ => What::Quick(Quick::Tray),
            }
        }
        "wifi" | "wifi-refreshing" => {
            st.net.scanning = name == "wifi-refreshing";
            What::Quick(Quick::Wifi)
        }
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "mixer" | "mixer-empty" => {
            st.mixer = true;
            if name == "mixer-empty" {
                st.sound.sessions.clear();
            }
            What::Quick(Quick::Main)
        }
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "player" => {
            // A large cover; the one of the example is small, as those of browsers are.
            if let Some((p, _, tint)) = st.cover.take() {
                let big: Vec<u8> = (0..384 * 384).flat_map(|i| { let at = ((i / 384 / 4) * 96 + (i % 384) / 4) * 4; p.bgra[at..at + 4].to_vec() }).collect();
                st.cover = Some((Arc::new(Pixels { w: 384, h: 384, bgra: big.clone() }), Bitmap::new(384, 384, big), tint));
            }
            What::Player
        }
        "player-small" => What::Player,
        "bar-clock-even" | "bar-clock-rows" | "bar-clock-time" => {
            use smooth_core::config::ClockLook;
            st.cfg.bar.clock_look = if name.ends_with("even") { ClockLook::Even } else if name.ends_with("rows") { ClockLook::Rows } else { ClockLook::Time };
            What::Island(Island::Status)
        }
        "bar-clock" => What::Island(Island::Status),
        "day" => What::Day,
        "home-split" => {
            st.cfg.bar.shows = smooth_core::config::Shows::Greeting;
            What::Home
        }
        "bar-music" => What::Island(Island::Music),
        "settings-find" | "settings-found" => {
            let mut all = vec![];
            let ctx = Ctx { apps: 1, monitor: 1, w: 1920.0, h: 1080.0 };
            let _ = Gfx::new().and_then(|g| g.offscreen(1, 1, 1.0, |p| all = views::settings::index(&mut Ui::new(p, &st, ctx))));
            st.rows = all;
            if name == "settings-find" {
                st.drafts.insert(Field::Settings, TextBox::new("clock"));
                st.field = Some(Field::Settings);
                What::Settings(Page::General)
            } else {
                st.sought = settings_found(&st.rows, "gaming").first().map(|r| r.1.place.clone());
                What::Settings(st.sought.as_ref().map_or(Page::General, |s| s.page))
            }
        }
        "find-setting" => {
            let mut all = vec![];
            let ctx = Ctx { apps: 1, monitor: 1, w: 1920.0, h: 1080.0 };
            let _ = Gfx::new().and_then(|g| g.offscreen(1, 1, 1.0, |p| all = views::settings::index(&mut Ui::new(p, &st, ctx))));
            st.rows = all;
            st.drafts.insert(Field::Search, TextBox::new("clock style"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(&st, "clock style");
            What::Find
        }
        "settings-renew" => {
            st.desk_old = true;
            What::Settings(Page::General)
        }
        "pill-renew" => {
            let n = os::notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: "One more step for the update".into(), body: "The desktop still runs the version before it.".into(), at: 0, face: None, link: None };
            st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(60), to: To::Renew });
            st.code = None;
            What::Island(Island::Pill)
        }
        "player-video" => {
            if let Some((p, _, tint)) = st.cover.take() {
                let wide: Vec<u8> = (0..400 * 225).flat_map(|i| { let at = ((i / 400 * 96 / 225) * 96 + (i % 400) * 96 / 400) * 4; p.bgra[at..at + 4].to_vec() }).collect();
                st.cover = Some((Arc::new(Pixels { w: 400, h: 225, bgra: wide.clone() }), Bitmap::new(400, 225, wide), tint));
            }
            st.cfg.look.album_colour = false;
            What::Player
        }
        "player-bare" => {
            st.cover = None;
            if let Some(t) = &mut st.track {
                (t.shuffle, t.repeat, t.duration, t.can_seek, t.sources, t.playing) = (None, None, 0.0, false, 1, false);
            }
            What::Player
        }
        "weather" => What::Weather,
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-bar" => What::Menu(Menu::Bar),
        "find-tool" => {
            st.drafts.insert(Field::Search, TextBox::new("disk management"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "disk management");
            What::Find
        }
        "menu-language" => What::Menu(Menu::Language),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code".into()),
        _ => match name.split_once('-') {
            Some(("settings", "permanent")) => {
                st.permanent = crate::state::Permanent { on: true, ..Default::default() };
                What::Settings(Page::General)
            }
            Some(("settings", "corners")) => {
                st.corners = (Some(10), Some(24));
                What::Settings(Page::Look)
            }
            Some(("menu", "permanent")) => {
                st.permanent = crate::state::Permanent { on: true, active: true, ..Default::default() };
                What::Menu(Menu::Bar)
            }
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("widget", i)) => What::Widget(island(i)?),
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                match mode {
                    "toast" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "reopen" => {
                        st.last = spots();
                        let n = os::notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: "Open the apps from last time?".into(), body: crate::reopen::names(st, &st.last), at: 0, face: None, link: None };
                        st.toast = Some(Toast { note: n, until: soon, to: To::Reopen });
                    }
                    "code" => {}
                    "volume" => st.volume_until = Some(soon),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search" | "find", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, false).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&st, &what, r), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 2.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if st.pal.dark { 0.011 } else { 0.005 }));
    }
    p.fill_gradient(r, radius, &[(0.0, st.pal.tint.0), (1.0, st.pal.tint.1)], false);
    if let Some(shine) = st.pal.shine {
        for i in 1..12 {
            let i = i as f32;
            p.stroke(r.inset(i, i), radius - i, 1.0, Color::WHITE.alpha(0.2 * (1.0 - i / 12.0).powi(3)));
        }
        p.stroke(r, radius, 1.0, shine.alpha(shine.a * 0.5));
        return;
    }
    p.stroke(r, radius, 1.0, st.pal.rim);
}

/// Some apps with places, for the pictures.
fn spots() -> Vec<smooth_core::reopen::Spot> {
    let r = rect(0.0, 0.0, 1920.0, 1040.0);
    ["Notes", "Calc", "MSEdge", "Paint"].map(|a| smooth_core::reopen::Spot::of(a, "", r, r, false, false)).into()
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            if matches!(w, What::Switcher) { p.stroke(r, q, 2.0, st.pal.accent) } else { p.fill(r, q, st.pal.track) }
        }
        for s in &out.sprites {
            draw_sprite(p, &st.pal, &s.draw, s.r);
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6, r.cy() - h / 2.0, 3.4, h), 1.7, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            p.inner(rect(r.x, r.y, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                let o = ui.out;
                if let Some((r, q)) = o.ring {
                    if matches!(w, What::Switcher) { p.stroke(r, q, 2.0, st.pal.accent) } else { p.fill(r, q, st.pal.track) }
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32, joined: bool) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    let (w, h) = match list.first() {
        None => (1920.0, 130.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        match list.first() {
            None => {
                let all = layout::islands(st, sh, &mut ctx, joined);
                let down = |r: Rect| r.offset(0.0, h - ctx.h);
                for (_, r) in layout::plates(st, &all, None) {
                    if joined {
                        p.fill(down(layout::strip(st, ctx)), 0.0, st.pal.solid);
                    } else {
                        glass(p, st, down(r), st.cfg.bar.corners.into());
                    }
                }
                for (i, r) in all {
                    let r = down(r);
                    let what = What::Island(i);
                    if i == Island::Pill {
                        glass(p, st, r, views::radius(st, &what, r));
                    }
                    view(p, st, ctx, &what, r);
                }
            }
            Some(x) => {
                let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                glass(p, st, r, views::radius(st, x, r));
                view(p, st, ctx, x, r);
            }
        }
    })?;
    Ok((pw, ph, px))
}

/// A made-up day, so that every view has something to show.
fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.left = vec![Island::Tray, Island::Pill, Island::Wallpaper, Island::Github];
    cfg.bar.right = vec![Island::Cpu, Island::Gpu, Island::Memory, Island::Disk, Island::Status, Island::ShowDesktop];
    cfg.bar.shows = smooth_core::config::Shows::Everything;
    cfg.home = smooth_core::config::Home { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 };
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, language: "en", accent: None });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.remove(Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.remove(Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.cfg.look.theme = if dark { smooth_core::config::Theme::Dark } else { smooth_core::config::Theme::Light };
    st.pal = st.cfg.look.palette((dark, None), st.accent);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        shuffle: Some(true),
        repeat: Some(os::media::Repeat::Off),
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        mic: Some(false),
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        scanning: false,
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy };
    st.stats = os::stats::Stats { cpu: 0.41, gpu: 0.23, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20 })
        .collect();
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
    };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent { title: "Call the bank".into(), start: day.at(17 * 60 + 30) }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Light under the pointer that all but touches what is beside it looks like a mistake.
    #[test]
    fn highlights_keep_apart() {
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let sh = &gfx.shared;
        let mut names: Vec<String> = "settings-workspaces pill-reopen start-all search-sum switcher-cards switcher-compact group menu-group home home-exact month notes start search search:file code clips clips-pictures clips-search shot switcher windows media-preview quick tray-quick tray-pins wifi bluetooth mixer sound power player bar-music day home-split settings-renew settings-find settings-found pill-renew player-small player-video player-bare weather menu menu-language menu-start menu-uninstall pill-toast pill-agent pill-shot pill-code pill-timer pill-music"
            .split(' ')
            .map(String::from)
            .collect();
        names.extend(Page::ALL.iter().map(|p| format!("settings-{p:?}").to_lowercase()));
        names.extend(Island::ALL.iter().map(|i| format!("widget-{i:?}").to_lowercase()));
        let mut bad = vec![];
        for full in &names {
            let mut st = demo(true, None, None);
            let name = full.split(':').next().unwrap();
            let Some(list) = pick(&mut st, name) else { panic!("{name}") };
            let Some(what) = list.first() else { continue };
            if full.ends_with(":file") {
                let f = os::files::Hit { name: "win.ini".into(), path: r"C:\Windows\win.ini".into(), folder: false };
                st.results = vec![crate::search::file_hit(&f)];
                st.selected = 0;
            }
            let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
            let (w, h) = views::size(&st, sh, ctx, what);
            let mut all = vec![];
            gfx.offscreen(w as u32, h as u32, 1.0, |p| {
                let mut ui = Ui::new(p, &st, ctx);
                views::draw(&mut ui, what);
                let out = ui.out;
                let body = out.body;
                all.push(out.spots);
                if let Some((a, h)) = body {
                    p.inner(rect(0.0, 0.0, a.w, h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::body(&mut ui, what);
                        all.push(ui.out.spots);
                    });
                }
            })
            .unwrap();
            for spots in all {
                let lit: Vec<&Spot> = spots.iter().filter(|s| s.glow.is_some()).collect();
                for (i, a) in lit.iter().enumerate() {
                    for b in &lit[i + 1..] {
                        let dx = (b.r.x - a.r.right()).max(a.r.x - b.r.right());
                        let dy = (b.r.y - a.r.bottom()).max(a.r.y - b.r.bottom());
                        let gap = dx.max(dy);
                        // The parts of a switch share one trough, and in a menu there is never more than one light.
                        let switch = dx > dy && matches!((&a.role, &b.role), (Role::Radio(_), Role::Radio(_)));
                        let menu = full.starts_with("menu");
                        if gap > -0.5 && gap < 3.9 && dx.min(dy) < -4.0 && !switch && !menu {
                            bad.push(format!("{full}: {gap:.1} {} {:?} | {:?}", if dy > dx { "v" } else { "h" }, a.label, b.label));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
    }
}
