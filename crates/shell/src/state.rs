//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island, Shows};
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// The time and the calendar, when the greeting on the bar opens the rest of Home.
    Day,
    /// What is playing, large.
    Player,
    Start,
    /// The quick search in the upper part of the screen.
    Find,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The apps that share a button.
    Group(String),
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    /// The screen with all ways to leave.
    Power,
    Menu(Menu),
    Tip(String),
    Settings(Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    Group(String),
    StartApp(String),
    StartFolder(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    /// The languages to choose from.
    Language,
    Power,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Keys,
    About,
}
/// Where a row of the settings is: the page, the heading above it, and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub page: Page,
    pub section: String,
    pub title: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub place: Place,
    pub sub: String,
}
/// The rows that answer `q`, the best first. What is said below a name counts less than the name.
pub fn settings_found<'a>(rows: &'a [Row], q: &str) -> Vec<(i32, &'a Row)> {
    use smooth_core::search::score;
    let mut v: Vec<(i32, &Row)> = rows
        .iter()
        .filter_map(|r| {
            // There whole words count, or letters from all over it would do.
            let more = score(q, &format!("{} {} {}", r.place.title, r.place.section, r.sub)).filter(|_| q.split_whitespace().all(|w| [&r.place.title, &r.place.section, &r.sub].iter().any(|t| t.to_lowercase().contains(&w.to_lowercase())))).map(|s| s / 2 - 100);
            Some((score(q, &r.place.title).max(more)?, r))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}
impl Page {
    pub const ALL: [Page; 8] = [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Folder,
    Search,
    Todo,
    Agenda,
    WifiPassword,
    Town,
    Github,
    Calendar,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// Words of one's own for the greeting.
    Greeting,
    /// A pattern of what the search leaves out.
    Hide,
    /// The search in the settings.
    Settings,
    /// The name of a workspace, by its number.
    Workspace(u8),
    /// One of the main colours of the theme in use.
    Colour(smooth_core::config::Paint),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
    EdgeGap,
    Corners,
    PanelCorners,
    AllCorners,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
    /// Into the settings of the board.
    Firmware,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    RunBox,
    /// Further windows of the app that is pointed at.
    MorePreviews(isize),
    /// Another folder for the search.
    ChoosePlace,
    /// Forget what the search has learned.
    Forget,
    Admin(String),
    NewWindow(String),
    /// One app to another, or into a group.
    GroupApps(String, String),
    LeaveGroup(String),
    Ungroup(String),
    /// Switch the microphone off or on.
    Mic,
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    GroupPin(String, Option<String>),
    ViewFolder(Option<String>),
    AllApps(bool),
    /// Open the apps from last time, or not.
    Reopen(bool),
    SaveWorkspace,
    OpenWorkspace(usize),
    DeleteWorkspace(usize),
    RemoveFolder(String),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    ShowDesktop,
    CloseWindow(isize),
    OpenPlayer,
    Media(os::media::Cmd),
    Timer(i64),
    /// So many seconds more or less on the timer about to be started.
    TimerPick(i64),
    /// Show or hide the hours, minutes and seconds of that timer.
    TimerExact,
    /// Set how long focus lasts, or be done with it.
    FocusLength,
    /// A column of those, in steps of so many seconds: the wheel turns it.
    TimerUnit(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    /// A line as for the Run window, and whether as administrator.
    Run(String, bool),
    /// Our file manager, or that of Windows.
    Files,
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    /// Be the shell of Windows from the next sign-in on, or not any more.
    Permanent(bool),
    /// Windows' own old tools: `None` as Windows made them, else dark in one of these ways.
    DarkTools(Option<smooth_core::config::OldTools>),
    /// The corners of all windows, chosen but not yet applied.
    Corners(Option<u8>),
    CornersApply,
    PermanentLater,
    /// Start the desktop again, with the new version.
    RenewDesktop,
    /// Open the settings where this one is.
    Setting(Place),
    /// Archives open in the built-in file manager, or in the program Windows has for them.
    /// Ends what runs in the background for nothing.
    Clean,
    ColorPicker,
    /// Look for a new version, or put the one that is ready in place.
    Update,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}
impl Hit {
    /// What to draw for it: folders and drives have Nova's own icon.
    pub fn face(&self) -> &IconRef {
        match &self.icon {
            _ if self.kind != smooth_core::i18n::tr("Folder") => &self.icon,
            IconRef::File(p) if p.trim_end_matches('\\').ends_with(':') => &IconRef::Glyph(crate::ui::g::DISK),
            _ => &IconRef::Glyph(crate::ui::g::FOLDER),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    /// It asks whether the apps from last time are to be opened.
    Reopen,
    /// The desktop is still that from before an update.
    Renew,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// How long a login code is offered.
pub const CODE: Duration = Duration::from_secs(45);
impl Code {
    /// Until when it is worth coming up for. It is offered for longer than anyone wants it in the way.
    pub fn news(&self, seconds: u32) -> Instant {
        if self.copied { self.until } else { self.until - CODE + Duration::from_secs(seconds.into()).min(CODE) }
    }
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
    /// Nothing at all: there is no greeting, or it only tells of something that is not there now.
    Nothing,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    /// The program behind a player, as long as we run: it can be started again after its window was closed.
    pub player_files: HashMap<String, String>,
    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    /// The desktop still runs the version from before an update; it is being started again.
    pub desk_old: bool,
    pub desk_busy: bool,
    /// Every row of the settings, to look for, and the one that is being pointed out.
    pub rows: Vec<Row>,
    pub sought: Option<Place>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    /// Seconds the timer of the home panel would run.
    pub timer_pick: i64,
    pub timer_exact: bool,
    /// The timer card sets the length of focus.
    pub focus_set: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub gpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub brightness_hint: Option<f32>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub github: Vec<(Date, u8, u32)>,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    /// The button on which a dragged app would join a group now.
    pub merging: Option<String>,
    pub folder_edit: Option<String>,
    pub folder_view: Option<String>,
    /// Start shows all apps instead of the pinned ones.
    pub all_apps: bool,
    /// Sums that were copied and what they came to, the last one first. Only until Nova ends.
    pub sums: Vec<(String, String)>,
    /// What was open at the end of the last session, until it is opened again.
    pub last: Vec<smooth_core::reopen::Spot>,
    pub spaces: Vec<smooth_core::reopen::Workspace>,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// Everything in the settings of Windows. Empty until it has been read.
    pub pages: Vec<smooth_core::pages::Page>,
    pub learned: smooth_core::learned::Learned,
    /// Files that were opened before and are not there now.
    pub gone: std::collections::HashSet<String>,
    /// The quick search is the Run window now.
    pub run_box: bool,
    /// Which part of the windows of an app is shown, when they are too many for the screen.
    pub preview_page: usize,
    /// The windows in the order they came up. The previews keep it, whatever is in front.
    pub came: Vec<isize>,
    /// Windows there is no live picture of.
    pub blank: std::collections::HashSet<isize>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub autostart: bool,
    pub permanent: Permanent,
    /// Windows' own old tools are dark.
    pub dark_tools: bool,
    /// The corners of all windows, as they are and as they are wanted. `None`: as Windows made them.
    pub corners: (Option<u8>, Option<u8>),
    /// Cleaning up (`None`), or the memory that gave.
    pub freed: Option<Option<u64>>,
    pub update: crate::update::Stage,
}

/// Nova Desktop instead of Explorer, for good.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Permanent {
    /// Set up in Windows.
    pub on: bool,
    /// So it is in this session. That follows with the next sign-in.
    pub active: bool,
    /// Windows is asking for permission, or it is being done.
    pub busy: bool,
    /// The question to sign out has been put off.
    pub later: bool,
}
impl Permanent {
    /// What makes no sense without Explorer is not shown: to quit, to start with Windows, and to take its place in parts.
    pub fn fixed(self) -> bool {
        self.on || self.active
    }
    pub fn asks(self) -> bool {
        self.on != self.active && !self.busy && !self.later
    }
}

impl State {
    /// The settings as they count: without Explorer there is nobody else for its work.
    pub fn general(&self) -> smooth_core::config::General {
        let g = self.cfg.general.clone();
        if self.permanent.active { smooth_core::config::General { replace_taskbar: true, own_files: true, own_desktop: false, ..g } } else { g }
    }
    /// What to call the user: the name from the settings, else the one Windows knows.
    pub fn name(&self) -> &str {
        Some(self.cfg.general.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&self.user)
    }
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: cfg.look.palette((look.dark, look.accent), accent),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            player_files: HashMap::new(),
            players: vec![],
            desk_old: false,
            desk_busy: false,
            rows: vec![],
            sought: None,
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            timer_pick: 600,
            timer_exact: false,
            focus_set: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            gpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            brightness_hint: None,
            volume_until: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            github: vec![],
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            merging: None,
            folder_edit: None,
            folder_view: None,
            all_apps: false,
            sums: vec![],
            last: vec![],
            spaces: vec![],
            drafts: Default::default(),
            field: None,
            results: vec![],
            pages: vec![],
            learned: Default::default(),
            gone: Default::default(),
            run_box: false,
            preview_page: 0,
            came: vec![],
            blank: Default::default(),
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            autostart: false,
            permanent: Permanent::default(),
            dark_tools: false,
            corners: (None, None),
            freed: None,
            update: Default::default(),
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// Nova's own icon for an app that is a part of Windows.
    pub fn sign(&self, id: &str) -> Option<char> {
        crate::tools::sign(id).or_else(|| self.app(id).and_then(|a| crate::tools::sign(&a.target)))
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    /// The app that starts this file, given only by its name.
    pub fn program(&self, name: &str) -> Option<String> {
        let same = |p: &str| p.contains('\\') && p.rsplit('\\').next().is_some_and(|f| f.eq_ignore_ascii_case(name));
        self.apps.iter().find(|a| same(&a.target)).map(|a| a.id.clone())
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The buttons on the bar of that screen: the apps of a group are one.
    pub fn buttons_on(&self, monitor: isize) -> Vec<Task> {
        smooth_core::tasks::buttons(&self.tasks_on(monitor), &self.cfg.bar.groups)
    }
    /// What is in a group, in the order of the bar.
    pub fn members(&self, group: &str, monitor: isize) -> Vec<Task> {
        let Some(g) = self.cfg.bar.groups.get(group) else { return vec![] };
        self.tasks_on(monitor).into_iter().filter(|t| g.contains(&t.id)).collect()
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// Those of an app in the order of their previews.
    pub fn previews(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let mut v = self.windows_on(id, monitor);
        v.sort_by_key(|w| self.came.iter().position(|h| *h == w.hwnd).unwrap_or(usize::MAX));
        v
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        // This question stays for a minute: what is new goes before it.
        let asks = self.toast.as_ref().is_some_and(|t| matches!(t.to, To::Reopen | To::Renew));
        let fresh = self.code.as_ref().is_some_and(|c| c.news(self.cfg.alerts.seconds) > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && (asks || shot > toast) {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() && !(asks && fresh) {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else {
            self.greeting()
        }
    }
    /// Has it something to say that cannot wait?
    pub fn speaks(&self) -> bool {
        match self.pill() {
            Pill::Volume | Pill::Toast | Pill::Shot => true,
            Pill::Code => self.code.as_ref().is_some_and(|c| c.news(self.cfg.alerts.seconds) > Instant::now()),
            _ => false,
        }
    }
    /// What it shows the rest of the time.
    pub fn greeting(&self) -> Pill {
        let next = || self.next_event().map(|(start, title)| Pill::Next(start, title.into()));
        match self.cfg.bar.shows {
            _ if !self.cfg.bar.has(Island::Pill) => Pill::Nothing,
            Shows::Greeting => Pill::Idle,
            Shows::Text if self.cfg.bar.text.trim().is_empty() => Pill::Nothing,
            Shows::Text => Pill::Idle,
            Shows::Music => self.track.as_ref().map_or(Pill::Nothing, |_| Pill::Media),
            Shows::Timer => self.timer.as_ref().map_or(Pill::Nothing, |_| Pill::Timer),
            Shows::Event => next().unwrap_or(Pill::Nothing),
            Shows::Everything => self.anything(),
        }
    }
    fn anything(&self) -> Pill {
        // The music has a block of its own.
        let alone = self.cfg.bar.has(Island::Music);
        if self.timer.is_some() {
            Pill::Timer
        } else if !alone && self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if !alone && self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own).filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_found_by_its_name_first() {
        let row = |title: &str, section: &str, sub: &str| Row { place: Place { page: Page::Bar, section: section.into(), title: title.into() }, sub: sub.into() };
        let all = [row("Graphics card", "Blocks", ""), row("Power screen", "Basics", "Opens over the clock"), row("Clock style", "Look", "")];
        let found = |q| settings_found(&all, q).into_iter().map(|r| r.1.place.title.as_str()).collect::<Vec<_>>();
        assert_eq!(found("clock"), ["Clock style", "Power screen"]);
        assert_eq!(found("blocks graphics"), ["Graphics card"]);
        assert!(found("zebra").is_empty());
    }
    #[test]
    fn the_chosen_name_goes_before_that_of_windows() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.user = "Ada Nowak".into();
        assert_eq!(st.name(), "Ada Nowak");
        st.cfg.general.name = "Ola".into();
        assert_eq!(st.name(), "Ola");
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn the_greeting_says_what_was_chosen() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(os::media::Track { app: "player".into(), title: "Song".into(), artist: String::new(), cover: None, playing: false, position: 0.0, duration: 0.0, at: Instant::now(), can_next: false, can_prev: false, can_seek: false, shuffle: None, repeat: None, sources: 1 });
        assert_eq!(st.pill(), Pill::Nothing, "there is none by default");
        st.cfg.bar.show(Island::Pill);
        for (shows, pill) in [(Shows::Greeting, Pill::Idle), (Shows::Music, Pill::Media), (Shows::Everything, Pill::Media), (Shows::Timer, Pill::Nothing), (Shows::Event, Pill::Nothing), (Shows::Text, Pill::Nothing)] {
            st.cfg.bar.shows = shows;
            assert_eq!(st.pill(), pill, "{shows:?}");
        }
        st.cfg.bar.text = "Drink water".into();
        assert_eq!(st.pill(), Pill::Idle);
        // The volume goes before all that, with a greeting or without.
        st.volume_until = Some(Instant::now() + Duration::from_secs(9));
        assert!(st.pill() == Pill::Volume && st.speaks());
        st.cfg.bar.remove(Island::Pill);
        assert!(st.pill() == Pill::Volume && st.speaks());
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.cfg.bar.show(Island::Pill);
        st.cfg.bar.shows = Shows::Everything;
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false }];
        assert_eq!(st.pill(), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
}
