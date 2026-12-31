//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::{self, Color, Main, Palette};
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// The clock on the bar: the date small beside the time, both alike, one above the other, or only the time.
    ClockLook { Line, Even, Rows, Time }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// What the bar does on a screen with a maximised window: its blocks become one solid strip, or one of glass, they
    /// only turn solid, or nothing.
    Maximised { Join, JoinGlass, Darken, Ignore }
);
choice!(
    /// What the greeting says while there is nothing that cannot wait.
    Shows { Greeting, Text, Everything, Music, Timer, Event }
);
choice!(Glass { Live, Liquid, Solid });
choice!(
    /// How the icons of apps look. All but `Original` put the sign of each on a tile of the same shape.
    Icons { Original, Dark, Clear, Tinted }
);
choice!(Theme { Dark, Light, Auto });
choice!(
    /// `None`: everything is simply there.
    MotionStyle { Calm, Springy, None }
);
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(
    /// How Alt+Tab shows the windows: all of them in rows, or the chosen one large between its neighbours.
    Switcher { Grid, Cards, Compact }
);
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Maximised {
    pub fn joins(self) -> bool {
        matches!(self, Maximised::Join | Maximised::JoinGlass)
    }
    pub fn solid(self) -> bool {
        matches!(self, Maximised::Join | Maximised::Darken)
    }
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
    Gpu,
    /// What is playing, and only while something is.
    Music,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
        Island::Gpu,
        Island::Music,
    ];
    /// The apps and the clock are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub switcher: Switcher,
    pub reopen: Reopen,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    /// Folders and Win+E open the file manager in here.
    #[serde(alias = "own_apps")]
    pub own_files: bool,
    pub smooth_snip: bool,
    /// Without ours: the snipping tool of Windows, or none at all.
    pub windows_snip: bool,
    /// A right click on the desktop opens the menu in here, and Ctrl+V there copies with us.
    pub own_desktop: bool,
    /// Alt+Space opens the quick search.
    pub find_key: bool,
    /// The Run window is ours.
    pub own_run: bool,
    pub settings_key: u8,
    pub clock: Clock,
    pub week_starts_monday: bool,
    /// Power opens a screen instead of a menu.
    pub power_screen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    pub icons: Icons,
    /// How they look where they are dark at all.
    pub old_tools: OldTools,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`, `wallpaper` or `windows`; empty is the colour of the text.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub genie: bool,
    pub marquee: bool,
    pub album_colour: bool,
    /// What the user has changed in the two themes.
    pub black: Colours,
    pub white: Colours,
}
/// Windows' own old tools, such as the Device Manager.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OldTools {
    #[default]
    Black,
    /// Frosted glass, as dark as ours.
    Glass,
}
/// `#rrggbb`; empty is Nova's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    pub glass: String,
    pub border: String,
    pub text: String,
    pub muted: String,
}
/// One of the main colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Paint {
    Glass,
    Border,
    Text,
    Muted,
    Accent,
}
impl Paint {
    pub const ALL: [Paint; 5] = [Paint::Glass, Paint::Border, Paint::Text, Paint::Muted, Paint::Accent];
}
impl Look {
    /// Black that lets a little of what is behind it through.
    pub const TINT: f32 = 0.86;
    pub fn dark(&self, windows: bool) -> bool {
        match self.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => windows,
        }
    }
    /// The colours as chosen, the last one for highlights. `windows`: its theme is dark, and its accent. `wall`: the accent of the wallpaper.
    fn main(&self, windows: (bool, Option<u32>), wall: Color) -> (Main, Color) {
        let dark = self.dark(windows.0);
        let (c, own) = (if dark { &self.black } else { &self.white }, Main::new(dark));
        let of = |s: &str, own| Color::parse(s).unwrap_or(own);
        let main = Main { glass: of(&c.glass, own.glass), border: of(&c.border, own.border), text: of(&c.text, own.text), muted: of(&c.muted, own.muted) };
        let accent = match self.accent.as_str() {
            "wallpaper" => wall,
            "windows" => windows.1.map_or(main.text, |c| color::readable(color::rgb(c))),
            c => of(c, main.text),
        };
        (main, accent)
    }
    pub fn palette(&self, windows: (bool, Option<u32>), wall: Color) -> Palette {
        let (main, accent) = self.main(windows, wall);
        let mut p = if self.glass == Glass::Liquid { Palette::liquid(accent, self.tint, &main) } else { Palette::new(accent, self.tint, &main) };
        p.plate = crate::tile::Tile::new(self.icons, &p).map(|t| t.plate);
        p
    }
    pub fn paint(&self, p: Paint, windows: (bool, Option<u32>), wall: Color) -> Color {
        let (m, accent) = self.main(windows, wall);
        match p {
            Paint::Glass => m.glass,
            Paint::Border => m.border,
            Paint::Text => m.text,
            Paint::Muted => m.muted,
            Paint::Accent => accent,
        }
    }
    pub fn paint_mut(&mut self, p: Paint, dark: bool) -> &mut String {
        let c = if dark { &mut self.black } else { &mut self.white };
        match p {
            Paint::Glass => &mut c.glass,
            Paint::Border => &mut c.border,
            Paint::Text => &mut c.text,
            Paint::Muted => &mut c.muted,
            Paint::Accent => &mut self.accent,
        }
    }
}

choice!(
    /// The apps that were open at the end of the last session, after signing in.
    Reopen { Ask, Always, Never }
);
/// The sign on the start button, in the colour of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    #[default]
    Windows,
    Nova,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    /// The three blocks, and what is in each of them.
    pub left: Vec<Island>,
    pub middle: Vec<Island>,
    pub right: Vec<Island>,
    /// Corner radius of the blocks.
    pub corners: u8,
    /// Of the panels that open above them.
    pub panel_corners: u8,
    /// What is on the start button, unless there is a picture for it.
    pub mark: Mark,
    pub clock_look: ClockLook,
    pub maximised: Maximised,
    pub shows: Shows,
    /// Words of one's own for the greeting.
    pub text: String,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub work_area_gap: u8,
    pub edge_gap: u8,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    /// Pointing at a preview shows the window in full size.
    pub peek: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_on_left: bool,
    /// Start opens in the middle of the screen instead of above the bar.
    pub start_in_middle: bool,
    /// Apps that share one button, each group under a name that begins with `GROUP`.
    pub groups: BTreeMap<String, Vec<String>>,
    /// The microphone has a button next to the clock, where there is one.
    pub mic: bool,
    pub start_folders: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    pub all_tray_icons: bool,
}

impl Bar {
    pub const GROUP: &str = "group:";
    /// Is this the name of a group, and not of an app?
    pub fn is_group(id: &str) -> bool {
        id.starts_with(Self::GROUP)
    }
    /// The group an app is in.
    pub fn group_of(&self, app: &str) -> Option<&str> {
        self.groups.iter().find(|g| g.1.iter().any(|a| a == app)).map(|g| g.0.as_str())
    }
    /// Put `app` together with another app, or into a group.
    pub fn join(&mut self, with: &str, app: &str) {
        if with == app || Self::is_group(app) {
            return;
        }
        let home = if Self::is_group(with) { Some(with.to_string()) } else { self.group_of(with).map(str::to_string) };
        if home.is_some() && self.group_of(app) == home.as_deref() {
            return;
        }
        for g in self.groups.values_mut() {
            g.retain(|a| a != app);
        }
        let home = home.filter(|h| self.groups.contains_key(h));
        match home {
            Some(h) => self.groups.entry(h).or_default().push(app.into()),
            None if Self::is_group(with) => {}
            None => {
                let free = (1..).map(|n| format!("{}{n}", Self::GROUP)).find(|k| !self.groups.contains_key(k)).unwrap_or_default();
                self.groups.insert(free, vec![with.into(), app.into()]);
            }
        }
        self.groups.retain(|_, g| g.len() > 1);
    }
    /// Take an app out of its group. One alone is no group.
    pub fn leave(&mut self, app: &str) {
        for g in self.groups.values_mut() {
            g.retain(|a| a != app);
        }
        self.groups.retain(|_, g| g.len() > 1);
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            self.show(Island::Tray);
        }
    }
    pub fn blocks(&self) -> [&Vec<Island>; 3] {
        [&self.left, &self.middle, &self.right]
    }
    pub fn blocks_mut(&mut self) -> [&mut Vec<Island>; 3] {
        [&mut self.left, &mut self.middle, &mut self.right]
    }
    /// Which block it is in, and where in there.
    pub fn place(&self, i: Island) -> Option<(usize, usize)> {
        self.blocks().iter().enumerate().find_map(|(b, v)| Some((b, v.iter().position(|x| *x == i)?)))
    }
    pub fn has(&self, i: Island) -> bool {
        self.place(i).is_some()
    }
    pub fn remove(&mut self, i: Island) {
        self.blocks_mut().into_iter().for_each(|v| v.retain(|x| *x != i));
    }
    /// Take it from where it is to a place in a block, counted without it.
    pub fn put(&mut self, i: Island, block: usize, at: usize) {
        self.remove(i);
        let v = &mut self.blocks_mut()[block];
        v.insert(at.min(v.len()), i);
    }
    /// The music was one of the things the greeting could show. It has a block of its own now, where the greeting was.
    fn music_alone(&mut self) {
        if self.shows == Shows::Music {
            self.shows = Shows::Greeting;
            if let Some((block, at)) = self.place(Island::Pill) {
                self.remove(Island::Pill);
                if !self.has(Island::Music) {
                    self.put(Island::Music, block, at);
                }
            }
        }
    }
    /// Where it goes when it is switched on and nobody says where.
    pub fn show(&mut self, i: Island) {
        if self.has(i) {
            return;
        }
        match i {
            Island::Tray | Island::Pill | Island::Music => self.put(i, 0, usize::MAX),
            Island::Apps => self.put(i, 1, usize::MAX),
            Island::Status | Island::ShowDesktop => self.put(i, 2, usize::MAX),
            _ => {
                let clock = self.right.iter().position(|x| *x == Island::Status);
                self.put(i, 2, clock.unwrap_or(usize::MAX));
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
    pub const GAP_MAX: u8 = 32;
    pub const CORNERS_MAX: u8 = 20;
    pub const PANEL_CORNERS_MAX: u8 = 32;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    /// What is searched besides the apps.
    pub settings: bool,
    pub files: bool,
    pub folders: bool,
    pub commands: bool,
    pub actions: bool,
    /// Where files are looked for. `None`: in the folders everyone has.
    pub places: Option<Vec<String>>,
    /// Patterns of what is not to be found, such as `*.log`.
    pub hide: Vec<String>,
    /// Remember what is opened and picked, see `learned`.
    pub learn: bool,
    /// What Start shows below its search, from the top.
    pub parts: Vec<Part>,
}
impl SearchCfg {
    /// Is anything on the disks searched?
    pub fn disk(&self) -> bool {
        self.files || self.folders
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Pinned,
    Apps,
    Recent,
    Places,
}
impl Part {
    pub const ALL: [Part; 4] = [Part::Pinned, Part::Apps, Part::Recent, Part::Places];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            own_files: true,
            smooth_snip: true,
            windows_snip: true,
            own_desktop: true,
            find_key: true,
            own_run: true,
            settings_key: 0,
            clock: Clock::Auto,
            switcher: Switcher::Grid,
            reopen: Reopen::Ask,
            week_starts_monday: true,
            power_screen: false,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            glass: Glass::Live,
            icons: Icons::Original,
            old_tools: OldTools::Black,
            tint: Look::TINT,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Calm,
            speed: MotionSpeed::Normal,
            genie: false,
            marquee: true,
            album_colour: true,
            black: Colours::default(),
            white: Colours::default(),
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            left: vec![Apps, Tray],
            middle: vec![],
            right: vec![Status],
            corners: 8,
            panel_corners: 28,
            mark: Mark::Windows,
            clock_look: ClockLook::Line,
            maximised: Maximised::Join,
            shows: Shows::Greeting,
            text: String::new(),
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            hide: Hide::Never,
            reserve_space: true,
            work_area_gap: 8,
            edge_gap: 5,
            icon_size: 26.0,
            magnify: true,
            peek: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_on_left: true,
            start_in_middle: false,
            groups: BTreeMap::new(),
            mic: true,
            start_folders: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            all_tray_icons: false,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: false, timer: false, stash: false, todo: false, notifications: false, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, settings: true, files: true, folders: true, commands: true, actions: true, places: None, hide: vec![], learn: true, parts: vec![Part::Pinned, Part::Apps, Part::Recent] }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: false, codes: false, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(mut t) = text.parse::<toml::Table>() else { return Config::default() };
        // An island this version does not know must not cost the block the others.
        for block in ["left", "middle", "right"] {
            if let Some(v) = t.get_mut("bar").and_then(|b| b.get_mut(block)).and_then(|o| o.as_array_mut()) {
                v.retain(|i| i.clone().try_into::<Island>().is_ok());
            }
        }
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        for block in self.bar.blocks_mut() {
            block.retain(|i| seen.insert(*i));
        }
        for must in [Island::Apps, Island::Status] {
            self.bar.show(must);
        }
        self.bar.music_alone();
        self.bar.corners = self.bar.corners.min(Bar::CORNERS_MAX);
        // An app is in one group only.
        let mut met = vec![];
        for g in self.bar.groups.values_mut() {
            g.retain(|a| !met.contains(a) && { met.push(a.clone()); true });
        }
        self.bar.groups.retain(|k, g| Bar::is_group(k) && g.len() > 1);
        self.bar.panel_corners = self.bar.panel_corners.min(Bar::PANEL_CORNERS_MAX);
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { Look::TINT };
        self.bar.work_area_gap = self.bar.work_area_gap.min(Bar::GAP_MAX);
        self.bar.edge_gap = self.bar.edge_gap.min(Bar::GAP_MAX);
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        let mut seen = vec![];
        self.search.parts.retain(|p| !seen.contains(p) && { seen.push(*p); true });
        for dark in [true, false] {
            for p in Paint::ALL.into_iter().filter(|p| *p != Paint::Accent) {
                let s = self.look.paint_mut(p, dark);
                if Color::parse(s).is_none() {
                    s.clear();
                }
            }
        }
        if !matches!(self.look.accent.as_str(), "" | "windows" | "wallpaper") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_gets_a_block_where_the_greeting_showed_it() {
        let c = Config::parse("[bar]\nleft = [\"tray\", \"pill\"]\nshows = \"music\"\n");
        assert_eq!((c.bar.left.as_slice(), c.bar.shows), ([Island::Tray, Island::Music].as_slice(), Shows::Greeting));
        let c = Config::parse("[bar]\nleft = [\"pill\"]\nshows = \"everything\"\n");
        assert_eq!(c.bar.left, [Island::Pill], "all kinds of news go on as they were");
    }
    #[test]
    fn apps_join_and_leave_a_group() {
        let mut b = Bar::default();
        b.join("a", "b");
        assert_eq!(b.groups["group:1"], ["a", "b"]);
        b.join("group:1", "c");
        b.join("b", "d");
        assert_eq!(b.groups["group:1"], ["a", "b", "c", "d"]);
        // From one group to another, and what is left of the first is none any more.
        b.join("x", "y");
        b.join("group:1", "y");
        assert_eq!((b.groups.len(), b.group_of("y"), b.group_of("x")), (1, Some("group:1"), None));
        for (with, app) in [("a", "a"), ("a", "b"), ("group:9", "z"), ("a", "group:1")] {
            let was = b.clone();
            b.join(with, app);
            assert_eq!(b, was, "{with} {app}");
        }
        for a in ["b", "c", "d"] {
            b.leave(a);
        }
        assert_eq!(b.groups["group:1"], ["a", "y"]);
        b.leave("a");
        assert!(b.groups.is_empty());
        let c = Config::parse("[bar.groups]\n\"group:1\" = [\"a\", \"b\"]\n\"group:2\" = [\"b\", \"c\"]\nmine = [\"d\", \"e\"]");
        assert_eq!(c.bar.groups.keys().collect::<Vec<_>>(), ["group:1"]);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!c.bar.has(Island::ShowDesktop));
        c.bar.show(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn bar_gaps_are_independent_and_old_settings_keep_the_edge_default() {
        let old = Config::parse("[bar]\nwork_area_gap = 19");
        assert_eq!((old.bar.edge_gap, old.bar.work_area_gap), (5, 19));
        let changed = Config::parse("[bar]\nedge_gap = 24\nwork_area_gap = 0");
        assert_eq!((changed.bar.edge_gap, changed.bar.work_area_gap), (24, 0));
        assert_eq!(Config::parse("[bar]\nedge_gap = 240").bar.edge_gap, Bar::GAP_MAX);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\nleft = [\"pill\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.has(Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert_eq!(c.bar.left, [Island::Pill, Island::Tray]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.put(Island::Tray, 2, 0);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!((c.bar.left.as_slice(), c.bar.right.as_slice()), (&[Island::Pill][..], &[Island::Tray, Island::Status][..]));
    }
    #[test]
    fn everything_has_one_place_in_one_block() {
        let mut b = Bar::default();
        assert_eq!(b.blocks(), [&vec![Island::Apps, Island::Tray], &vec![], &vec![Island::Status]]);
        for i in Island::ALL {
            b.show(*i);
            b.show(*i);
        }
        assert_eq!(b.blocks().iter().map(|v| v.len()).sum::<usize>(), Island::ALL.len());
        assert_eq!(b.right.last(), Some(&Island::ShowDesktop), "the corner of the screen");
        b.put(Island::Cpu, 0, 0);
        assert_eq!(b.place(Island::Cpu), Some((0, 0)));
        b.put(Island::Cpu, 0, 9);
        assert_eq!(b.place(Island::Cpu), Some((0, b.left.len() - 1)));
        b.remove(Island::Cpu);
        assert!(!b.has(Island::Cpu));
        // Twice, unknown or missing: every block is repaired, and nothing else is lost.
        let c = Config::parse("[bar]\nleft = [\"cpu\", \"ai\", \"cpu\", \"status\"]\nright = [\"cpu\", \"status\", \"gpu\"]\nmiddle = []");
        assert_eq!(c.bar.blocks(), [&vec![Island::Cpu, Island::Status], &vec![Island::Apps], &vec![Island::Gpu]]);
        assert_eq!(Config::parse("[bar]\ncorners = 200").bar.corners, Bar::CORNERS_MAX);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\nleft = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, Look::TINT, "Ola", Size::Normal));
        assert_eq!(c.bar.blocks(), [&vec![Island::Cpu], &vec![Island::Apps], &vec![Island::Status]]);
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
    #[test]
    fn the_themes_have_colours_that_can_be_changed() {
        let (blue, sys) = (color::rgb(0x7aa2f7), (false, Some(0x3060c0)));
        let mut c = Config::parse("[look]\n[look.black]\nglass = \"#101820\"\ntext = \"nonsense\"\n");
        assert_eq!((c.look.black.glass.as_str(), c.look.black.text.as_str()), ("#101820", ""));
        let p = c.look.palette(sys, blue);
        assert!(p.dark, "black is the default, whatever Windows has");
        assert_eq!((p.solid.hex().as_str(), p.text, p.accent), ("#101820", Color::WHITE, Color::WHITE));
        c.look.accent = "wallpaper".into();
        assert_eq!(c.look.palette(sys, blue).accent, blue);
        c.look.theme = Theme::Light;
        c.look.accent.clear();
        let p = c.look.palette(sys, blue);
        assert_eq!((p.solid, p.accent, p.rim), (Color::WHITE, Color::BLACK, color::rgb(0xdcdcdc)), "the other theme keeps its own");
        *c.look.paint_mut(Paint::Border, false) = "#ff0000".into();
        let back = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(back.look, c.look);
    }
}
