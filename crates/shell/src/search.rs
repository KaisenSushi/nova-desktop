//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::search::Only;
use smooth_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

pub fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
pub fn file_hit(f: &smooth_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), LATE);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

/// Files come a moment later. They stand below what is there already, so that nothing moves under the pointer.
const LATE: i32 = 39;
pub fn late(h: &Hit) -> bool {
    matches!(h.icon, IconRef::File(_)) && h.score == LATE
}
/// Are they the same file, however its path is written?
pub fn same_file(a: &Hit, b: &Hit) -> bool {
    matches!((&a.icon, &b.icon), (IconRef::File(x), IconRef::File(y)) if x.trim_end_matches('\\').to_lowercase() == y.trim_end_matches('\\').to_lowercase())
}
/// Files opened from here before, as they are remembered. Whether they still are there only the disk knows, see `State::gone`.
pub fn remembered(st: &State, q: &str) -> Vec<Hit> {
    if !st.cfg.search.learn {
        return vec![];
    }
    let now = smooth_platform::util::now();
    let taste = st.learned.taste(q, now);
    let hide = search::Hidden::new(&st.cfg.search.hide);
    let hide = &hide;
    let of = |kind: &'static str| {
        let taste = &taste;
        st.learned.most_used(kind, now).into_iter().filter(|p| !st.gone.contains(*p)).filter_map(move |p| {
            let name = p.rsplit('\\').next()?;
            let s = search::score(q, name).filter(|s| *s >= 480 && !hide.path(p))? + taste.bonus(&format!("{kind}{p}"));
            let mut h = file_hit(&smooth_platform::files::Hit { name: name.into(), path: p.into(), folder: kind == "folder:" });
            h.score = s - 60;
            Some(h)
        })
    };
    let on = |kind: bool, name| if kind { Some(of(name)) } else { None }.into_iter().flatten();
    let mut v: Vec<_> = on(st.cfg.search.files, "file:").chain(on(st.cfg.search.folders, "folder:")).collect();
    v.sort_by_key(|h| -h.score);
    v.truncate(2);
    v
}
/// How the search remembers a result. `None`: nothing to be remembered, such as what was looked for on the web.
pub fn key(h: &Hit) -> Option<String> {
    Some(match (&h.act, &h.icon) {
        (Act::Launch(id), _) => format!("app:{id}"),
        (Act::Url(p), IconRef::File(_)) => format!("{}:{p}", if h.kind == tr("Folder") { "folder" } else { "file" }),
        (Act::Run(line, _), _) if h.kind == tr("Run") => format!("run:{line}"),
        (Act::Run(..) | Act::Url(_), _) if h.sub == tr("Windows settings") || h.sub == tr("Windows tools") => format!("set:{}", h.title),
        (Act::Setting(_), _) => format!("set:{} › {}", h.sub, h.title),
        _ if h.kind == tr("Command") && h.sub == smooth_core::APP => format!("do:{}", h.title),
        _ => return None,
    })
}
/// The Run window: the line as it is, then lines from before, then tools.
fn run_box(st: &State, q: &str) -> Vec<Hit> {
    let line = |l: &str, sub: &str, score| {
        let mut h = hit(l, sub, IconRef::Glyph(g::PROMPT), tr("Run"), Act::Run(l.into(), false), score);
        h.more = vec![(g::SHIELD, tr("Run as administrator"), Act::Run(l.into(), true))];
        h
    };
    let mut v = vec![line(q, tr("Open"), 9000)];
    let low = q.to_lowercase();
    let before = if st.cfg.search.learn { st.learned.most_used("run:", smooth_platform::util::now()) } else { vec![] };
    v.extend(before.into_iter().filter(|l| l.to_lowercase().starts_with(&low) && *l != q).take(3).enumerate().map(|(i, l)| line(l, tr("Before"), 8000 - i as i32)));
    v.extend(crate::tools::hits(st, q).into_iter().filter(|h| h.sub == tr("Windows tools")));
    sort(&mut v);
    v
}

/// What to ask the disks for, if anything.
pub fn for_files<'a>(st: &State, query: &'a str) -> Option<&'a str> {
    let q = query.trim();
    if st.run_box || !st.cfg.search.disk() || q.chars().count() < 2 {
        return None;
    }
    match search::only(q) {
        (Only::All, q) | (Only::Files, q) => Some(q),
        // Nothing of that kind: it was no prefix.
        (_, _) => results_of(st, q).is_none().then_some(q),
    }
}
/// The answers of the one kind that a prefix asks for. `None`: there is no prefix, or nothing to be found with it.
fn results_of(st: &State, query: &str) -> Option<Vec<Hit>> {
    let (only, q) = search::only(query);
    let mut v = match only {
        Only::All => return None,
        Only::Files if !st.cfg.search.disk() => return None,
        Only::Files => remembered(st, q),
        // Whatever is switched off for the search of everything can still be asked for.
        _ => every(st, q, only),
    };
    if only != Only::Files && v.is_empty() {
        return None;
    }
    sort(&mut v);
    Some(v)
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    if st.run_box {
        return run_box(st, q);
    }
    if let Some(v) = results_of(st, q) {
        return v;
    }
    plain(st, q)
}
/// Without looking for a prefix.
pub fn plain(st: &State, query: &str) -> Vec<Hit> {
    every(st, query.trim(), Only::All)
}
fn every(st: &State, q: &str, only: Only) -> Vec<Hit> {
    let all = only == Only::All;
    let on = |kind, switch| only == kind || all && switch;
    let cfg = &st.cfg.search;
    let now = smooth_platform::util::now();
    let nothing = Default::default();
    let taste = if st.cfg.search.learn { &st.learned } else { &nothing }.taste(q, now);
    let mut v = vec![];
    if let Some(p) = smooth_platform::files::typed_path(q).filter(|_| all) {
        // Until the disk has answered, so that Enter opens it at once and does not ask the web.
        let at = std::path::Path::new(&p);
        let (name, dir) = (at.file_name().unwrap_or(at.as_os_str()).to_string_lossy(), at.parent().map(|d| d.to_string_lossy()).unwrap_or_default());
        return vec![hit(&name, &dir, IconRef::Glyph(g::FILE), tr("File"), Act::Url(p.clone()), 58)];
    }
    // `12*3+` is still the sum it was: whoever types on should not see it come and go.
    let begun = q.trim_end_matches(|c: char| c.is_whitespace() || "+-*/×÷^(".contains(c));
    let comma = smooth_platform::util::decimal_comma();
    if let Some((x, q)) = [q, begun].into_iter().find_map(|q| Some((calc::eval(q, comma)?, q))).filter(|_| all) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(s) = quickadd::timer(q).filter(|_| on(Only::Commands, cfg.actions)) {
        v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
    }
    if let Some((name, url)) = search::shortcut(q).filter(|_| all) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    for a in st.apps.iter().filter(|_| on(Only::Apps, true)) {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            v.push(app_hit(st, &a.id, s + known));
        }
    }
    let commands: [(&'static str, char, Act); 12] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands.into_iter().filter(|_| on(Only::Commands, cfg.actions)) {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (n, w) in st.spaces.iter().enumerate().filter(|_| on(Only::Commands, true)) {
        if let Some(s) = search::score(q, &w.name).max(search::score(q, tr("Workspace"))) {
            v.push(hit(&w.name, &crate::reopen::names(st, &w.spots), IconRef::Glyph(g::WINDOW), tr("Workspace"), Act::OpenWorkspace(n), s - 30));
        }
    }
    for (name, url, glyph) in PAGES.iter().filter(|_| on(Only::Settings, cfg.settings)) {
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
        }
    }
    if on(Only::Commands, cfg.commands) {
        v.extend(crate::tools::hits(st, q));
    }
    for h in &mut v {
        if let Some(k) = key(h) {
            h.score += taste.bonus(&k);
            // The whole name is no guess.
            h.score += 300 * h.title.chars().map(search::fold).eq(q.chars().map(search::fold)) as i32;
        }
    }
    // The short names above are for what is looked for most.
    let known: Vec<String> = v.iter().map(|h| h.title.to_lowercase()).collect();
    // Asked for by themselves there is room for more of them.
    let most = if only == Only::Settings { crate::views::start::ROWS } else { 3 };
    let pages = smooth_core::pages::find(if on(Only::Settings, cfg.settings) { &st.pages } else { &[] }, q, most + known.len(), |p| taste.bonus(&format!("set:{}", p.title)));
    v.extend(pages.into_iter().filter(|(_, p)| !known.contains(&p.title.to_lowercase())).take(most).map(|(s, p)| {
        let act = if p.link.starts_with("ms-settings:") || p.link.starts_with("windowsdefender:") { Act::Url(p.link.clone()) } else { Act::Run(p.link.clone(), false) };
        hit(&p.title, tr("Windows settings"), IconRef::Glyph(p.glyph.unwrap_or(g::SETTINGS)), tr("Settings"), act, s - 60)
    }));
    // Our own settings, each with a way straight to it.
    if on(Only::Settings, cfg.settings) && q.chars().count() >= 2 {
        // An app that is called much the same is more likely to be meant, and what hardly fits must not push the web out.
        v.extend(settings_found(&st.rows, q).into_iter().filter(|(s, _)| *s > 90).take(if only == Only::Settings { 6 } else { 3 }).map(|(s, r)| {
            let (glyph, page) = crate::views::settings::page(r.place.page);
            let mut h = hit(&r.place.title, &format!("{} › {page}", smooth_core::APP), IconRef::Glyph(glyph), tr("Settings"), Act::Setting(r.place.clone()), s / 2);
            h.score += key(&h).map_or(0, |k| taste.bonus(&k));
            h
        }));
    }
    let hide = search::Hidden::new(&cfg.hide);
    v.retain(|h| !hide.name(&h.title));
    if !all {
        return v;
    }
    v.extend(remembered(st, q));
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    let e = st.cfg.search.engine;
    v.push(hit(q, &tr("Search with {}").replace("{}", e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), 40));
    sort(&mut v);
    if cfg.disk() && q.chars().count() >= 2 {
        // Room below for the files, which come later; the web stays.
        let web = v.pop();
        v.truncate(crate::views::start::ROWS - 3);
        v.extend(web);
    }
    v
}
pub fn sort(v: &mut [Hit]) {
    // Files come in the order of how well they answer, which stays.
    let len = |h: &Hit| if matches!(h.icon, IconRef::File(_)) { 0 } else { h.title.len() };
    v.sort_by(|a, b| b.score.cmp(&a.score).then(len(a).cmp(&len(b))));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    let kept = previous.iter().filter(|h| late(h) && !v.iter().any(|x| same_file(x, h))).cloned().collect::<Vec<_>>();
    v.extend(kept);
    sort(&mut v);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn an_app_comes_before_a_setting_of_that_name() {
        let mut st = state();
        st.apps.push(smooth_platform::apps::App { id: "gh".into(), name: "GitHub Desktop".into(), ..Default::default() });
        let row = |title: &str, sub: &str| Row { place: Place { page: Page::Bar, section: "Blocks".into(), title: title.into() }, sub: sub.into() };
        st.rows = vec![row("GitHub", ""), row("Clock style", ""), row("Power screen", "opens over the clockwork")];
        let v = plain(&st, "github");
        assert_eq!(v[0].title, "GitHub Desktop");
        assert!(v.iter().any(|h| matches!(&h.act, Act::Setting(p) if p.title == "GitHub")));
        assert_eq!(plain(&st, "clock style")[0].title, "Clock style");
        assert!(plain(&st, "clock style").iter().any(|h| h.kind == tr("Web")));
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("timer 1h 30m"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    fn page(title: &str, words: &str, link: &str) -> smooth_core::pages::Page {
        smooth_core::pages::Page { title: title.into(), words: words.split(';').map(String::from).collect(), link: link.into(), ..Default::default() }
    }
    #[test]
    fn what_was_picked_comes_first_the_next_time() {
        let mut st = state();
        assert_eq!(results(&st, "not")[0].title, "Notion");
        let h = results(&st, "not").into_iter().find(|h| h.title == "Notepad").unwrap();
        st.learned.picked("not", &key(&h).unwrap(), smooth_platform::util::now());
        assert_eq!(results(&st, "not")[0].title, "Notepad");
        assert_eq!(results(&st, "notion")[0].title, "Notion", "a whole name is no guess");
    }
    #[test]
    fn a_file_opened_before_is_there_at_once() {
        let mut st = state();
        let now = smooth_platform::util::now();
        st.learned.used(r"file:C:\Docs\budget.xlsx", now);
        st.learned.used("folder:C:\\Docs\\Budgets\\", now);
        let titles = |st: &State| results(st, "bud").iter().map(|h| (h.title.clone(), h.kind)).collect::<Vec<_>>();
        assert!(titles(&st).contains(&("budget.xlsx".into(), "File")) && titles(&st).contains(&("Budgets".into(), "Folder")));
        // The same one from the disk is not there twice.
        let again = file_hit(&smooth_platform::files::Hit { name: "Budget.xlsx".into(), path: r"c:\docs\Budget.xlsx".into(), folder: false });
        assert!(results(&st, "bud").iter().any(|h| same_file(h, &again)));
        st.gone.insert(r"C:\Docs\budget.xlsx".into());
        assert_eq!(titles(&st).iter().filter(|t| t.0.starts_with("bud")).count(), 1, "only the web");
        st.cfg.search.learn = false;
        assert!(!titles(&st).iter().any(|t| t.1 == "Folder"));
    }
    #[test]
    fn a_letter_in_front_asks_for_one_kind() {
        let mut st = state();
        st.pages = vec![page("Steam option", "", "ms-settings:x")];
        smooth_core::pages::prepare(&mut st.pages);
        let kinds = |st: &State, q: &str| results(st, q).iter().map(|h| h.kind).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        assert_eq!((kinds(&st, "a ste"), kinds(&st, "s ste"), kinds(&st, "> lock")), (vec!["App"], vec!["Settings"], vec!["Command"]));
        assert!(results(&st, "f ste").is_empty() && for_files(&st, "f ste") == Some("ste"), "they come from the disk");
        assert_eq!((for_files(&st, "a ste"), for_files(&st, "ste"), for_files(&st, "s")), (None, Some("ste"), None));
        let file = file_hit(&smooth_platform::files::Hit { name: "ste.txt".into(), path: r"C:\ste.txt".into(), folder: false });
        assert_eq!(refresh(&st, "f ste", &[file]).len(), 1, "what the disk had is kept");
        // It was no prefix after all.
        assert!(results(&st, "a quiet place").iter().any(|h| h.kind == "Web" && h.title == "a quiet place"));
        assert_eq!(for_files(&st, "a quiet place"), Some("a quiet place"));
        st.cfg.search.settings = false;
        assert!(!kinds(&st, "steam").contains(&"Settings") && kinds(&st, "s steam") == ["Settings"], "still there when asked for");
    }
    #[test]
    fn what_is_hidden_is_not_found() {
        let mut st = state();
        st.learned.used(r"file:C:\Docs\notes.log", smooth_platform::util::now());
        assert!(results(&st, "not").iter().any(|h| h.title == "notes.log"));
        st.cfg.search.hide = vec!["*.log".into(), "Notion".into()];
        assert!(!results(&st, "not").iter().any(|h| h.title == "notes.log" || h.title == "Notion"));
    }
    #[test]
    fn what_goes_to_the_web_is_not_remembered() {
        let st = state();
        assert!(["how tall is it", "rust-lang.org", "yt lofi", "2+2"].iter().all(|q| key(&results(&st, q)[0]).is_none()));
    }
    #[test]
    fn every_page_of_the_settings_is_found_but_they_do_not_flood_the_list() {
        let mut st = state();
        st.pages = vec![page("Night light", "blue light", "ms-settings:nightlight"), page("Fonts", "typeface", "control.exe /name Microsoft.Fonts")];
        st.pages.extend((0..9).map(|i| page(&format!("Steam option {i}"), "", "ms-settings:x")));
        smooth_core::pages::prepare(&mut st.pages);
        assert!(matches!(&results(&st, "typeface")[0].act, Act::Run(l, false) if l.starts_with("control.exe")));
        assert_eq!(results(&st, "night light").iter().filter(|h| h.title == "Night light").count(), 1, "it is on the short list already");
        let v = results(&st, "steam");
        assert!(v[0].title == "Steam" && v.iter().filter(|h| h.kind == "Settings").count() == 3);
    }
    #[test]
    #[ignore = "measures: cargo test --profile fast -p smooth-shell -- --ignored one_key_press --nocapture"]
    fn one_key_press() {
        let mut st = state();
        st.apps = (0..250).map(|i| smooth_platform::apps::App { id: format!("app{i}"), name: format!("Some Program Number {i} for Windows"), ..Default::default() }).collect();
        st.pages = smooth_platform::pages::all(&std::env::temp_dir().join("nova-pages-test.json"));
        smooth_core::pages::prepare(&mut st.pages);
        for i in 0..400 {
            st.learned.used(&format!("file:C:\\\\Windows\\\\{i}.txt"), i);
            st.learned.picked(&format!("s{i}"), &format!("app:app{i}"), i);
        }
        let mut worst = std::time::Duration::ZERO;
        for q in ["s", "se", "set", "sett", "settings", "some program", "p", "printer", "a", "display settings"] {
            for _ in 0..20 {
                let t = std::time::Instant::now();
                assert!(!results(&st, q).is_empty());
                worst = worst.max(t.elapsed());
            }
        }
        println!("slowest of 200 key presses, {} pages: {worst:?}", st.pages.len());
        assert!(worst.as_millis() < 16);
    }
    #[test]
    fn files_that_come_later_move_nothing() {
        let st = state();
        for q in ["not", "s", "zzzz"] {
            let mut v = results(&st, q);
            let before: Vec<_> = v.iter().map(|h| h.title.clone()).collect();
            v.extend(["a.txt", "b.txt"].map(|n| file_hit(&smooth_platform::files::Hit { name: n.into(), path: format!(r"C:\{n}"), folder: false })));
            sort(&mut v);
            assert!(before.len() + (q.len() > 1) as usize * 2 <= crate::views::start::ROWS || q.len() == 1, "they are seen");
            assert_eq!(v[..before.len()].iter().map(|h| h.title.clone()).collect::<Vec<_>>(), before, "{q}");
        }
    }
    #[test]
    fn the_run_window_takes_the_line_as_it_is() {
        let mut st = state();
        st.run_box = true;
        st.learned.used("run:ping -t 1.1.1.1", smooth_platform::util::now());
        let v = results(&st, "ping");
        assert!(matches!(&v[0].act, Act::Run(l, false) if l == "ping") && v[1].title == "ping -t 1.1.1.1");
        assert!(matches!(&results(&st, r"C:\Windows")[0].act, Act::Run(..)) && results(&st, " ").is_empty());
        assert_eq!(key(&v[0]).as_deref(), Some("run:ping"));
        assert!(results(&st, "devmgmt")[1..].iter().any(|h| h.title == "Device Manager"));
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        all.extend(crate::tools::TOOLS[..crate::tools::IN_MENU].iter().map(|t| t.name.to_string()));
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn a_path_is_not_for_the_web() {
        let path = r"C:\Some where\Green Meadow - promo.mp4";
        let v = results(&state(), path);
        assert!(v.len() == 1 && v[0].title == "Green Meadow - promo.mp4" && matches!(&v[0].act, Act::Url(u) if u == path));
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
