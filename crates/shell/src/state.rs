//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, FileManager, Island};
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::hours::{Log, Which};
use smooth_core::ics::Event;
use smooth_core::jumps::{Entry as Offer, Jumps};
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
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
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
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
    /// With what the app offers itself, as it was when the menu opened: nothing moves under the pointer.
    App(String, Rc<Jumps>),
    /// What is rarely needed of an app that fills its menu itself.
    AppMore(String),
    StartApp(String),
    /// Which folder of Start an app should go to.
    ToFolder(String),
    Folder(usize),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    /// The languages to choose from.
    Language,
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
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 11] = [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    /// What is being worked on, for the timesheet.
    Hours,
    /// Notifications of the programs for talking to each other, and all others.
    Chats,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    /// What is being worked on.
    Work,
    /// Whose work it can be.
    Client,
    Agenda,
    Timer,
    /// When to switch the computer off.
    Off,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// The address of the script with the tasks of Google.
    TasksScript,
    /// The client to sign in to Google with.
    GoogleClient,
    /// The name of the open folder in Start.
    FolderName,
    /// The search for apps to add to it.
    FolderApps,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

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
    Admin(String),
    NewWindow(String),
    /// Something an app offers in its menu.
    Jump(String, Rc<Offer>),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    /// Open a folder in Start, or go back from it.
    Folder(Option<usize>),
    /// Make one, perhaps with an app in it.
    FolderNew(Option<String>),
    FolderPut(usize, String),
    FolderTake(usize, String),
    /// By so many places.
    FolderMove(usize, isize),
    FolderDelete(usize),
    /// Choose the name and the apps of a folder.
    FolderArrange(usize, bool),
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
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    /// Switch the computer off in so many seconds, or so many later than planned.
    OffIn(i64),
    OffLater(i64),
    OffNever,
    Tab(Tab),
    /// The home panel with the messages from chats.
    Chats,
    /// The same with the hours.
    Hours,
    /// The same with what is to be done.
    Todo,
    /// The client meant by the `@` in the field.
    WorkFor(String),
    WorkStop(Which),
    WorkAgain(Which),
    WorkEdit(Which),
    WorkDelete(Which),
    /// The table for the timesheet, of the day or of the week.
    WorkCopy(bool),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    /// Write this sign where the user was writing, or only copy it.
    Sign(char),
    SignCopy(char),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    /// Tick off a task of Google, by its id, or take that back.
    TaskDone(String),
    TasksScript,
    TasksForget,
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    /// Those on this tab.
    NotesClear(Tab),
    CopyCode,
    Day(Date),
    Month,
    /// All of a day that does not fit below the calendar.
    WholeDay(bool),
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
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    Claude(Claude),
    GoogleSignIn,
    /// Do not wait for the browser any longer.
    GoogleStop,
    GoogleSignOut(String),
    GoogleForget,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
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
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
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
    /// The computer is about to be switched off: so many seconds.
    Off(i64),
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
}

/// What it says when none of that is the case; again the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Rest {
    /// Later today: when it starts, and its title.
    Event(i64, String),
    /// Things to do, and how many of them should have been done by now.
    Todo(usize, usize),
    /// The last thing that was copied.
    Copied(u64),
    Hello,
}

/// A calendar at an address.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub name: Option<String>,
    pub events: Vec<Event>,
    pub problem: Option<String>,
    /// How often in a row it has failed.
    pub failed: u32,
}

/// One thing to do.
#[derive(Clone)]
pub struct ToDo {
    pub title: String,
    pub done: bool,
    /// The day it was for, if that is over.
    pub late: Option<Date>,
    pub link: String,
    pub act: Act,
    /// Which to-do of this computer it is.
    pub own: Option<usize>,
}

/// One line of a day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub place: String,
    pub color: Option<Color>,
    pub link: String,
    pub meet: String,
    /// Which of the user's own events it is.
    pub own: Option<usize>,
    /// A task of Google: its id, and whether it is done.
    pub task: Option<(String, bool)>,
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

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    /// From all calendars, in order.
    pub events: Vec<Event>,
    pub google: smooth_core::google::Status,
    /// The calendars at addresses, by address.
    pub feeds: HashMap<String, Feed>,
    pub own: Vec<OwnEvent>,
    /// To-dos of this computer. Once Google has the tasks, those that are not there yet.
    pub todos: Vec<Todo>,
    pub tasks_of_google: smooth_core::google_tasks::Tasks,
    /// What was worked on, and which line of it is in the field to be changed.
    pub log: Log,
    pub fixing: Option<Which>,
    /// Which of the names on offer after an `@` is chosen.
    pub named: usize,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,
    /// The computer is to be switched off.
    pub off: Option<smooth_core::shutdown::Plan>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub whole_day: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// The open folder in Start, and whether it is being arranged.
    pub folder: Option<usize>,
    pub arrange: bool,
    /// An app is being dragged through Start, and this is below it.
    pub over: Option<crate::ui::Into>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// The signs next to them, and those used last.
    pub signs: Vec<char>,
    pub signs_used: Vec<char>,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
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
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            google: Default::default(),
            feeds: Default::default(),
            own: vec![],
            todos: vec![],
            tasks_of_google: Default::default(),
            log: Default::default(),
            fixing: None,
            named: 0,
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            off: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            whole_day: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            folder: None,
            over: None,
            arrange: false,
            clips: vec![],
            sort: Sort::All,
            signs: vec![],
            signs_used: vec![],
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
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
    /// How many signs fit in a row of the list, and in the one that is always at hand.
    pub const SIGNS: usize = 15;
    pub const AT_HAND: usize = 20;
    /// The signs the list of copied things offers.
    pub fn find_signs(&mut self) {
        let q = self.draft(Field::Clips).trim().to_string();
        self.signs = match self.sort {
            Sort::Signs => smooth_core::signs::find(&q),
            Sort::All if q.is_empty() => smooth_core::signs::quick(&self.signs_used, Self::AT_HAND),
            Sort::All => smooth_core::signs::find(&q).into_iter().take(Self::AT_HAND).collect(),
            _ => vec![],
        };
    }
    pub fn sign_lines(&self) -> Vec<(Option<smooth_core::signs::Group>, std::ops::Range<usize>)> {
        smooth_core::signs::lines(&self.signs, Self::SIGNS, self.draft(Field::Clips).trim().is_empty())
    }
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
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    /// As they were pinned.
    pub fn own_pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// The buttons they have.
    pub fn pins(&self) -> Vec<String> {
        smooth_core::tasks::buttons(self.own_pins(), self.files())
    }
    /// The app that stands for Explorer.
    pub fn files(&self) -> Option<&str> {
        self.cfg.bar.files.as_ref().map(|f| f.id.as_str())
    }
    /// Everything here that could stand for Explorer: known ones, and the one that does.
    pub fn file_managers(&self) -> Vec<FileManager> {
        let known = |n: &str| smooth_core::tasks::shows_files(n);
        let mut v: Vec<FileManager> = self.cfg.bar.files.iter().cloned().collect();
        let apps = self.apps.iter().filter(|a| known(&a.name)).map(|a| a.id.clone());
        // One that was only downloaded is in no list of apps, but it may be open or pinned.
        let open = self.tasks.iter().filter(|t| known(&self.app_name(&t.id))).map(|t| t.id.clone());
        for id in apps.chain(open) {
            if !v.iter().any(|f| f.id == id) {
                v.push(self.file_manager(&id));
            }
        }
        v
    }
    pub fn file_manager(&self, id: &str) -> FileManager {
        let window = || self.wins.iter().find(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id) && !w.exe.to_lowercase().ends_with("\\explorer.exe")).map(|w| w.exe.clone());
        let program = match self.app(id) {
            _ if id.contains(":\\") => id.to_string(),
            Some(a) if a.target.contains(":\\") => a.target.clone(),
            _ => window().unwrap_or_default(),
        };
        FileManager { id: id.into(), name: self.app_name(id), program }
    }
    /// The names Windows may know an app by, to ask for what it offers in its menu.
    pub fn whose(&self, id: &str) -> os::jumps::Who {
        let folders = |exe: &str| exe.to_lowercase().ends_with("\\explorer.exe");
        let explorer = id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER);
        // The button of a file manager may hold windows of Explorer too.
        let own = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id) && (explorer || !folders(&w.exe)));
        let pin = self.shortcuts.iter().filter(|s| s.file == id);
        let mut ids: Vec<String> = vec![];
        for n in own.map(|w| w.aumid.as_str()).chain(pin.map(|s| s.id.as_str())).chain([id]) {
            if !n.is_empty() && !ids.iter().any(|i| i == n) {
                ids.push(n.into());
            }
        }
        let program = if explorer { String::new() } else { self.file_manager(id).program };
        os::jumps::Who { ids, program, files: explorer || self.files() == Some(id) }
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
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if let Some(left) = self.off.and_then(|o| o.last) {
            Pill::Off(left)
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if let Some((start, title)) = self.next_event().filter(|e| self.near(e.0)) {
            // Music has to stand back for it.
            Pill::Next(start, title.into())
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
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
    /// In the last half hour before something begins, until it does.
    fn near(&self, start: i64) -> bool {
        (self.now + 1..=self.now + 1800).contains(&start)
    }
    /// Whether the pill shows something that is about to begin.
    pub fn soon(&self) -> bool {
        matches!(self.pill(), Pill::Next(start, _) if self.near(start))
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        self.timed().filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// Everything with a time.
    fn timed(&self) -> impl Iterator<Item = (i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own)
    }
    pub fn rest(&self) -> Rest {
        let tonight = self.today().add(1).at(0);
        if let Some((start, title)) = self.timed().filter(|e| e.0 > self.now && e.0 < tonight).min_by_key(|e| e.0) {
            return Rest::Event(start, title.into());
        }
        if self.cfg.home.todo {
            let open: Vec<_> = self.to_do().into_iter().filter(|t| !t.done).collect();
            if !open.is_empty() {
                return Rest::Todo(open.len(), open.iter().filter(|t| t.late.is_some()).count());
            }
        }
        // What was copied yesterday is no news.
        let fresh = |at: i64| os::util::now() - at < 12 * 3600;
        match self.stash.items.first() {
            Some(i) if self.cfg.bar.pill_clips && fresh(i.at) => Rest::Copied(i.id),
            _ => Rest::Hello,
        }
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| Entry {
                start: if e.all_day { a } else { e.start },
                end: if e.all_day { b } else { e.end },
                title: e.title.clone(),
                place: e.place.clone(),
                color: e.color,
                link: e.link.clone(),
                meet: e.meet.clone(),
                own: None,
                task: None,
            })
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| Entry {
            start: e.start,
            end: e.start,
            title: e.title.clone(),
            own: Some(i),
            ..Default::default()
        }));
        // Those of today are on the list of things to do.
        let tasks = self.tasks_of_google.list.iter().filter(|t| t.due == Some(day) && (day != self.today() || !self.cfg.home.todo));
        v.extend(tasks.map(|t| Entry { start: a, end: b, title: t.title.clone(), link: t.link.clone(), task: Some((t.id.clone(), t.done)), ..Default::default() }));
        v.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
        v
    }
    /// The calendar of Google that gets what is added here.
    pub fn target(&self) -> Option<&smooth_core::google::Calendar> {
        self.google.calendars.iter().find(|c| c.writable && c.id == self.cfg.feeds.new_events)
    }
    /// The list of things to do. Whether it is on this computer or with Google makes no difference.
    pub fn to_do(&self) -> Vec<ToDo> {
        let today = self.today();
        let mine = self.todos.iter().enumerate().map(|(i, t)| ToDo { title: t.text.clone(), done: t.done, late: None, link: String::new(), act: Act::TodoDone(i), own: Some(i) });
        let google = smooth_core::google_tasks::now(&self.tasks_of_google.list, today);
        let google =
            google.into_iter().map(|t| ToDo { title: t.title.clone(), done: t.done, late: t.due.filter(|d| *d < today && !t.done), link: t.link.clone(), act: Act::TaskDone(t.id.clone()), own: None });
        let mut v: Vec<ToDo> = google.chain(mine).collect();
        if self.tasks_of_google.linked {
            v.sort_by_key(|t| t.done);
        }
        v
    }
    /// Whose work it can be.
    pub fn clients(&self) -> Vec<String> {
        self.log.known(&self.cfg.hours.clients)
    }
    /// The names on offer while one is called with `@`.
    pub fn names(&self) -> Vec<String> {
        if self.field != Some(Field::Work) {
            return vec![];
        }
        smooth_core::hours::meant(self.draft(Field::Work), &self.clients())
    }
    /// The day on show, or its week: where it begins and how many days it has.
    pub fn work_span(&self, week: bool) -> (Date, i64) {
        if week {
            (self.day.week_start(self.cfg.general.week_starts_monday), 7)
        } else {
            (self.day, 1)
        }
    }
    /// The notifications on one of the two tabs that have some. Without a tab for chats they are with the others.
    pub fn notes_on(&self, t: Tab) -> impl Iterator<Item = &os::notify::Note> {
        let apart = self.cfg.home.chats;
        self.notes.iter().filter(move |n| (apart && n.chat.is_some()) == (t == Tab::Chats))
    }
    /// How many messages from chats wait; `None` if they have no tab.
    pub fn chats(&self) -> Option<usize> {
        let h = &self.cfg.home;
        (h.notifications && h.chats).then(|| self.notes_on(Tab::Chats).count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, ..Default::default() }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].start, v[0].end), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), ..Default::default() }];
        assert_eq!(st.pill(), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
    #[test]
    fn the_pill_glows_in_the_half_hour_before() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.own = vec![OwnEvent { title: "Dentist".into(), start: d.at(15 * 60) }];
        for (m, glows, shown) in
            [(13 * 60 + 50, false, false), (14 * 60 + 29, false, true), (14 * 60 + 30, true, true), (14 * 60 + 59, true, true), (15 * 60, false, true), (15 * 60 + 6, false, false)]
        {
            st.now = d.at(m);
            assert_eq!((st.soon(), matches!(st.pill(), Pill::Next(..))), (glows, shown), "{m}");
        }
        st.track = Some(os::media::Track {
            app: String::new(),
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 200.0,
            at: Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: false,
            sources: 1,
        });
        for (m, glows) in [(14 * 60 + 20, false), (14 * 60 + 40, true), (15 * 60 + 1, false)] {
            st.now = d.at(m);
            assert_eq!((st.soon(), st.pill() == Pill::Media), (glows, !glows), "{m}");
        }
    }
    #[test]
    fn the_bell_counts_only_what_its_tab_has() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = |id, chat| os::notify::Note { id, app: "x".into(), aumid: String::new(), title: String::new(), body: String::new(), at: 0, face: None, link: None, chat };
        st.notes = vec![note(1, None)];
        assert_eq!(st.chats(), Some(0));
        st.notes.push(note(2, Some(smooth_core::toast::Chat::WhatsApp)));
        st.notes.push(note(3, Some(smooth_core::toast::Chat::Meet)));
        assert_eq!(st.chats(), Some(2));
        st.cfg.home.chats = false;
        assert_eq!(st.chats(), None);
        (st.cfg.home.chats, st.cfg.home.notifications) = (true, false);
        assert_eq!(st.chats(), None);
    }
    #[test]
    fn a_pill_at_rest_says_something_useful() {
        use smooth_core::google_tasks::{Task as Chore, Tasks};
        use smooth_core::stash::StashKind;
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 28);
        st.now = d.at(9 * 60);
        assert_eq!((st.pill(), st.rest()), (Pill::Idle, Rest::Hello));
        st.stash.push(StashKind::Text("old".into()), os::util::now() - 86400, None);
        assert_eq!(st.rest(), Rest::Hello, "yesterday's is no news");
        st.stash.push(StashKind::Text("hunter2".into()), os::util::now(), None);
        let id = st.stash.items[0].id;
        assert_eq!(st.rest(), Rest::Copied(id));
        assert!(!crate::views::clips::kind(&st.stash.items[0]).contains("hunter2"), "everybody can see the bar");
        // The list is not behind the pill, so there is no reason to talk about it.
        st.cfg.bar.pill_clips = false;
        assert_eq!(st.rest(), Rest::Hello);
        st.cfg.bar.pill_clips = true;

        let chore = |id: &str, days, done| Chore { id: id.into(), title: id.into(), due: Some(d.add(days)), done, ..Default::default() };
        st.tasks_of_google = Tasks { linked: true, known: true, list: vec![chore("a", -1, false), chore("b", 0, false), chore("c", 0, true), chore("d", 3, false)], problem: None };
        assert_eq!(st.rest(), Rest::Todo(2, 1));

        let call = |start| Event { title: "Call".into(), start, end: start + 1800, ..Default::default() };
        st.events = vec![call(d.add(1).at(600)), call(d.at(8 * 60))];
        assert_eq!(st.rest(), Rest::Todo(2, 1), "neither tomorrow's nor one that is over");
        st.events.push(call(d.at(15 * 60 + 30)));
        assert_eq!((st.pill(), st.rest()), (Pill::Idle, Rest::Event(d.at(15 * 60 + 30), "Call".into())));
        st.now = d.at(15 * 60);
        assert_eq!(st.pill(), Pill::Next(d.at(15 * 60 + 30), "Call".into()));
    }
}
