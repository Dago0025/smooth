//! Everything the interface can show, and everything it can ask for.
use crate::ui::Badge;
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Maker, Phase};
use smooth_core::calendars::{self, Day};
use smooth_core::color::{Color, Contrast, Palette};
use smooth_core::config::{Agents, Animations, AppsOn, AtRest, Border, Calendar, Config, Corner, DateShows, FileManager, Hide, Island, Previews, Profile, Saving, Several, Target, Tool, TrayDrop};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::habits::Habits;
use smooth_core::hours::{Log, Which};
use smooth_core::i18n::{self, tr};
use smooth_core::ics::Event;
use smooth_core::jumps::{Entry as Offer, Jumps};
use smooth_core::lyrics::{self, Line};
use smooth_core::release::{Release, Version};
use smooth_core::start::{Folder, StartPins, Tile};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::{Aside, Task};
use smooth_core::usage::Plan;
use smooth_core::works::{End, Ended, Project, Who, Work};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// The music card of Home on its own.
    Player,
    /// The whole month, which the clock can open.
    Calendar,
    Start,
    StartFolder(u32),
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
    /// A notification on a card in a corner of the screen.
    Note,
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Vpn,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    /// With what the app offers itself, as it was when the menu opened: nothing moves under the pointer.
    App(String, Rc<Jumps>),
    /// What is rarely needed of an app that fills its menu itself.
    AppMore(String),
    /// An app with an icon for each window, and this one.
    One(String, isize, Rc<Jumps>),
    StartApp(String),
    /// Which folder of Start an app should go to.
    ToFolder(String),
    Folder(usize),
    StartFolder(u32),
    /// The letters all apps begin with.
    Letters,
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    /// The tools of Windows, as under Win+X.
    System,
    Power,
    /// The languages to choose from.
    Language,
    /// The calendars to choose from, for the months and as the second one.
    Calendar,
    SecondCalendar,
    /// The typefaces to choose from.
    Fonts,
    /// The screens to change the settings for.
    Screens,
    /// The ways to show the date.
    Date,
    /// The layouts of the keyboard to choose from.
    Keyboard,
    /// What the pill can show at rest.
    AtRest,
    /// What the web is searched with.
    Engine,
    /// The drives the disk island can be about.
    Drive,
    /// The network adapters to measure.
    Adapter,
    /// The graphics cards.
    Card,
    RecycleBin,
    /// The question before a page of the settings starts over, or with About all of them.
    Reset(Page),
    /// How much of the limits is on the bar.
    Limits,
    Stash(u64),
    /// Whoever sent a notification, or only flashed.
    Sender(String, bool),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
    /// The virtual desktops.
    Desktops,
    /// One from the list of those that take the most, and the question before it is ended. The list may look different by then.
    Program(os::stats::Process),
    End(os::stats::Process),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    /// What the islands are and show.
    Islands,
    /// Their icons on the bar, their windows and the switching between them.
    Apps,
    Home,
    Quick,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 14] =
        [Page::General, Page::Look, Page::Bar, Page::Islands, Page::Apps, Page::Home, Page::Quick, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    /// What is being worked on, for the timesheet.
    Hours,
    /// What the agents do, and their notifications.
    Agents,
    /// Notifications of the programs for talking to each other, and all others.
    Chats,
    Notes,
    /// The words of the song.
    Lyrics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    /// What is being worked on.
    Work,
    /// Whose work it can be.
    Client,
    /// The folder with the notes about the projects.
    Notes,
    /// What Claude or Antigravity should do.
    Ask,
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
    /// What the pill says at rest.
    Words,
    /// The address of a search engine of one's own.
    Engine,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The search in the settings.
    Find,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    Shadows,
    Corners,
    IconSize,
    Growth,
    Recent,
    Distance,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    Hibernate,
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

impl Act {
    /// The app that an icon stands for.
    pub fn app(&self) -> Option<&String> {
        match self {
            Act::App(id) | Act::One(id, _) => Some(id),
            _ => None,
        }
    }
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    /// Go to that second of the song.
    Seek(f64),
    /// The window of that app with the song that plays.
    Playing(String),
    /// One window of an app that has an icon for each.
    One(String, isize),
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
    StartTile(Tile),
    EditFolder(u32),
    Ungroup(u32),
    /// Take over what is pinned in the Start menu of Windows.
    TakePins,
    /// Open or close a folder in the list of all apps.
    AppFolder(String),
    /// Go to a letter in all apps.
    Letter(char),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    EndProgram(os::stats::Process),
    Window(isize),
    ShowDesktop,
    /// Go to that virtual desktop, or look at the windows of all of them when it is on show already.
    Desktop(usize),
    NewDesktop,
    CloseDesktop,
    TaskView,
    EmptyRecycleBin,
    /// Say nothing more about that app, or only not when it flashes; or do it again.
    Hush(String, bool),
    /// Let go of the drive with that number, so that it can be pulled out.
    Eject(u32),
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
    Stopwatch,
    /// Go on for five more minutes with what is over.
    Snooze,
    /// Go to a video call.
    Join(String),
    Tab(Tab),
    /// The home panel with the messages from chats.
    Chats,
    /// The same with the hours.
    Hours,
    /// The same with the agents of Claude and Antigravity.
    Works,
    /// Who is asked next, and the project meant by the `@` in the field.
    AskTo(Target),
    AskFor(String),
    /// Be told by Antigravity what it does, or no longer.
    Antigravity(bool),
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
    /// Change the settings for this screen, or for all.
    Only(Option<String>),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    /// Write this sign where the user was writing, or only copy it.
    Sign(char),
    SignCopy(char),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// Copy the words in a picture.
    Words(String),
    /// Look at what is selected in the list with all the room there is, or go back to the list.
    Peek,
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
    NotesDismiss(Vec<u32>),
    /// Show all notifications of a sender, or only the newest again.
    Unfold(String),
    CopyCode,
    Day(Date),
    Forecast(usize),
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
    Airplane(bool),
    Hotspot(bool),
    /// Connect a VPN, or let it go.
    Vpn(String, bool),
    Night(bool),
    /// Windows and the apps, not our own theme.
    AllDark(bool),
    /// Connect a paired device, or let it go.
    Device(u128, bool),
    Connect(String, bool),
    /// Shows what can be done with the network in use, or hides it.
    Network(String),
    Disconnect,
    /// Shows the password that is being typed, or hides it again.
    ShowPassword,
    /// Asks whether to forget this network, or stops asking.
    AskForget(Option<String>),
    Forget(String),
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    /// Mute all microphones, or none.
    Quiet(bool),
    /// Type with this layout.
    Keyboard(isize),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    RunDialog,
    /// As administrator?
    Terminal(bool),
    Url(String),
    Reveal(String),
    /// Take a file off the list of those opened last. The file itself stays.
    Unlist(String),
    Copy(String),
    Town(Town),
    /// The weather is to be that of where the computer is.
    Here,
    Set(Change),
    Autostart(bool),
    /// Copy this program to the user's programs and go on from there.
    Install,
    /// Write the settings into a file of the user's choice, or take them from one.
    ChooseTool(Tool),
    KeepSettings,
    LoadSettings,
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
    /// In seconds; 0 for a stopwatch.
    pub total: i64,
    /// When it ends, or for a stopwatch when it began.
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn new(secs: i64, focus: bool) -> Timer {
        Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus }
    }
    /// A stopwatch that has been going for so long.
    pub fn up(gone: Duration) -> Timer {
        let now = Instant::now();
        Timer { total: 0, ends: now.checked_sub(gone).unwrap_or(now), paused: None, focus: false }
    }
    pub fn counts_up(&self) -> bool {
        self.total == 0
    }
    /// What is left, or what has passed on a stopwatch.
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| if self.counts_up() { self.ends.elapsed() } else { self.ends.saturating_duration_since(Instant::now()) })
    }
    pub fn over(&self) -> bool {
        !self.counts_up() && self.paused.is_none() && self.left().is_zero()
    }
    /// The time to show, and how much of the ring is full.
    pub fn shown(&self) -> (String, f32) {
        let left = self.left().as_secs_f32();
        if self.counts_up() {
            (countdown(left as i64), left % 60.0 / 60.0)
        } else {
            (countdown(left.ceil() as i64), left / self.total as f32)
        }
    }
    pub fn go_on(&mut self) {
        if let Some(t) = self.paused.take() {
            self.ends = if self.counts_up() { Timer::up(t).ends } else { Instant::now() + t };
        }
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
    /// The same, but it only flashed.
    Flash,
    /// A thread of T3 Code.
    Thread(String),
    /// What one of Claude or Antigravity has done.
    Works,
    /// A file that was downloaded.
    File(String),
    Update,
    /// A timer that is over; whether it was one to focus.
    Timer(bool),
    /// Something in the calendar, with the address if it is a video call.
    Event(Option<String>),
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

/// The pill of one screen is pointed at while it shows music, and has keys for it. On an upright bar it lies down for the
/// pointer whatever it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keys {
    pub monitor: isize,
    /// How wide it was. It stays that way, or the keys would run away from the pointer with the next song.
    pub width: f32,
    /// Paused with them: the music stays, whatever else there is to show, so that it can go on.
    pub hold: bool,
}

/// Something small that has just changed: a sign, what it is, and how it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub glyph: char,
    pub what: String,
    pub how: &'static str,
    pub until: Instant,
}

/// How long paused music stays in the pill, where one can go on with it.
const SILENCE: Duration = Duration::from_secs(300);

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    /// The computer is about to be switched off: so many seconds.
    Off(i64),
    /// The language the keyboard has changed to.
    Keyboard,
    Light,
    /// Something small that has just changed.
    Hint,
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
    /// Agents have finished so many things. Who it was, if it was one, and whether that one has failed.
    Ended(usize, Option<(Who, bool)>),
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

/// A tray icon on the pointer. The settings change when it is let go.
pub struct TrayDrag {
    pub key: String,
    /// Taken from the bar, not from a panel.
    pub pinned: bool,
    pub to: TrayDrop,
}
impl TrayDrag {
    /// The pins after letting go. From the bar into a panel is off the bar as well.
    pub fn pins(&self, bar: &mut smooth_core::config::Bar) {
        let off = self.pinned && matches!(self.to, TrayDrop::Among(_));
        bar.drop_tray(&self.key, if off { &TrayDrop::Out } else { &self.to });
    }
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    /// The language is read from right to left, and so everything is laid out.
    pub rtl: bool,
    /// The day a week begins with in the region of Windows: 0 = Monday … 6 = Sunday.
    pub week: usize,
    /// While a contrast theme is on in Windows, its colours are the ones to use.
    pub contrast: Option<Contrast>,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,
    /// The typefaces there are, as of when the list was opened.
    pub fonts: Vec<String>,
    /// The file of the picture of the account.
    pub user_picture: Option<String>,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Those of them on other virtual desktops, if Windows is set to show them in Alt+Tab only and not on the bar.
    pub away: Vec<isize>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    /// Apps with windows that ask to be left out, and why. Those that are shown all the same are among them.
    pub left_out: Vec<(String, Aside)>,
    pub names: HashMap<String, String>,
    /// The profiles of browsers that have had a window, by the id of their button.
    pub profiles: HashMap<String, Profile>,
    pub active: isize,
    pub attention: HashSet<isize>,
    /// Apps whose icon in the notification area blinks, with that icon.
    pub blinking: HashMap<String, os::tray::Icon>,
    /// Apps that were closed, the last one first.
    pub closed: Vec<String>,
    /// The windows in the order they came.
    pub opened: Vec<isize>,
    /// What programs put on their taskbar buttons, by window.
    pub badges: HashMap<isize, Rc<Bitmap>>,
    /// How far programs are with something, by window.
    pub progress: HashMap<isize, os::tray::Progress>,
    /// The numbers of apps from the Store.
    pub numbers: os::badges::Numbers,
    pub tasks: Vec<Task>,
    /// It runs without a window, but with an icon in the notification area.
    pub in_tray: bool,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    /// Since when it has been silent.
    pub silent: Option<Instant>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    /// Not 0 while Windows saves energy, see `Ev::Saver`.
    pub saver: u8,
    pub can_hibernate: bool,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    /// Whether Windows and the apps are dark.
    pub all_dark: bool,
    /// Whether night light is on, if we can tell.
    pub night: Option<bool>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,
    /// The drives that can be pulled out, and the numbers of those that somebody wants to.
    pub drives: Vec<os::drives::Drive>,
    pub ejecting: Vec<u32>,
    /// What the keyboard types; without any layouts while nobody wants to know.
    pub keyboard: os::keyboard::Now,
    pub keyboard_until: Option<Instant>,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    /// The load of the graphics card that is shown.
    pub gpu: smooth_core::gpu::Past,
    pub traffic: VecDeque<(f32, f32)>,
    /// Those to choose from, as they were when somebody last wanted to.
    pub adapters: Vec<os::stats::Adapter>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    /// The sender whose notifications are all listed.
    pub unfolded: Option<String>,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    /// The app whose volume the pill shows, and how loud it is, if it is not that of everything.
    pub louder: Option<(String, f32)>,
    /// A new song, or one that was stopped or went on, is shown until then.
    pub song_until: Option<Instant>,
    /// Until then the pill of an upright bar lies down for what has begun, see `pill_news`.
    pub told_until: Option<Instant>,
    /// The screen where a panel is open in the place an upright pill would lie down in.
    pub no_place: Cell<Option<isize>>,
    /// The words of the song that plays. None of them can be known, too; `None` means nobody has said yet.
    pub lyrics: Option<Arc<[Line]>>,
    /// The brightness, 0–1, after its keys were pressed, and until when the pill shows it.
    pub light: Option<(f32, Instant)>,
    pub hint: Option<Hint>,
    pub keys: Option<Keys>,
    /// How bright the panel is in percent, if Windows tells.
    pub bright: Option<u8>,
    pub tray: Vec<os::tray::Icon>,
    pub tray_drag: Option<TrayDrag>,

    pub weather: Option<Weather>,
    /// The day whose hours the weather shows.
    pub forecast: usize,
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
    pub habits: Habits,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    /// A small picture of the desktop of each screen.
    pub desktops: std::collections::HashMap<isize, Rc<Bitmap>>,
    /// The virtual desktops, known while the bar has something to do with them.
    pub desks: os::desks::Desks,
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
    pub start_folder: Option<u32>,
    /// The folders that are open in the list of all apps.
    pub open_folders: std::collections::BTreeSet<String>,
    pub pin_drag: Option<smooth_core::start::Drag>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// The signs next to them, and those used last.
    pub signs: Vec<char>,
    pub signs_used: Vec<char>,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    /// What is selected in that list has all the room.
    pub peek: bool,
    /// Whether Windows can read words in pictures; asked when it first matters.
    pub reads: Option<bool>,
    pub screen_day: i64,
    /// The network whose password is asked for.
    pub wifi_ask: Option<String>,
    /// Whether that password can be read while it is typed.
    pub wifi_show: bool,
    /// The network in use, when it was clicked.
    pub wifi_open: Option<String>,
    /// The network that is forgotten if somebody says yes.
    pub wifi_forget: Option<String>,
    pub switch: Vec<isize>,
    /// The window under the pointer in the switcher.
    pub pointed: Option<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    /// All screens with a bar.
    pub bars: Vec<isize>,
    /// All that are connected, the main one first, with a bar or without.
    pub displays: Vec<Display>,
    /// The one the settings are changed for, if not for all of them.
    pub only: Option<String>,
    /// Where the slider for the size is, until everything is that large.
    pub size: Option<f32>,
    /// The only screen that tells about the newest notification or code; none if all of them do.
    pub told_on: Option<isize>,
    pub claude_ready: bool,
    /// Antigravity tells us what it does.
    pub hooked: bool,
    /// What the agents of Claude and Antigravity are working on, and what they have done today.
    pub works: Vec<Work>,
    /// What was finished and nobody has seen, and what was so until the tab was opened.
    pub ended: Ended,
    pub fresh: Vec<End>,
    pub projects: Vec<Project>,
    pub autostart: bool,
    /// This is the copy that `--install` made.
    pub installed: bool,
    /// How far the settings were moved from the middle of the screen.
    pub settings_at: (f32, f32),
}

/// A screen, as the settings list it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub monitor: isize,
    /// Stays the same when the computer or the screen starts again.
    pub key: String,
    pub name: String,
}
impl Display {
    /// Two of the same make get a number, from left to right.
    pub fn list(all: &[os::util::Monitor], names: &HashMap<String, os::util::MonitorName>) -> Vec<Display> {
        let name = |m: &os::util::Monitor| match names.get(&m.name) {
            Some(n) if !n.label.is_empty() => n.label.clone(),
            _ => tr("Screen {}").replace("{}", m.name.trim_start_matches(|c: char| !c.is_ascii_digit())),
        };
        let path = |m: &os::util::Monitor| names.get(&m.name).map(|n| &n.path);
        let display = |m: &os::util::Monitor| {
            let label = name(m);
            let same = || all.iter().filter(|o| name(o) == label);
            let before = same().filter(|o| (o.x, o.y) < (m.x, m.y)).count();
            Display {
                monitor: m.id,
                // Some virtual screens share one path. Their names in Windows are different.
                key: path(m).filter(|p| all.iter().filter(|o| path(o) == Some(*p)).count() == 1).unwrap_or(&m.name).clone(),
                name: if same().count() > 1 { format!("{label} ({})", before + 1) } else { label },
            }
        };
        all.iter().map(display).collect()
    }
}

/// A row in the list of notifications.
pub struct NoteRow {
    /// Which one it is.
    pub i: usize,
    /// The older ones of the same sender.
    pub behind: Vec<u32>,
    /// What unfolds them, on the newest one.
    pub group: Option<String>,
    /// All of that sender are listed.
    pub open: bool,
}
impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            rtl: false,
            week: 0,
            contrast: None,
            accent,
            now,
            user: String::new(),
            fonts: vec![],
            user_picture: None,
            apps: vec![],
            wins: vec![],
            away: vec![],
            owner: Default::default(),
            left_out: vec![],
            names: Default::default(),
            profiles: Default::default(),
            active: 0,
            attention: Default::default(),
            blinking: Default::default(),
            closed: vec![],
            opened: vec![],
            badges: Default::default(),
            progress: Default::default(),
            numbers: Default::default(),
            agents: None,
            tasks: vec![],
            in_tray: false,
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            silent: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            saver: 0,
            can_hibernate: false,
            screens: vec![],
            mode: None,
            all_dark: false,
            night: None,
            plans: vec![],
            drives: vec![],
            ejecting: vec![],
            in_use: Default::default(),
            keyboard: Default::default(),
            keyboard_until: None,
            stats: Default::default(),
            cpu: Default::default(),
            gpu: Default::default(),
            traffic: Default::default(),
            adapters: vec![],
            top: vec![],
            notes: vec![],
            notes_denied: false,
            unfolded: None,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            louder: None,
            song_until: None,
            told_until: None,
            no_place: Cell::new(None),
            lyrics: None,
            light: None,
            hint: None,
            keys: None,
            bright: None,
            tray: vec![],
            tray_drag: None,
            weather: None,
            forecast: 0,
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
            habits: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            desktops: Default::default(),
            desks: Default::default(),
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
            start_folder: None,
            open_folders: Default::default(),
            pin_drag: None,
            clips: vec![],
            sort: Sort::All,
            signs: vec![],
            signs_used: vec![],
            selected: 0,
            peek: false,
            reads: None,
            screen_day: 0,
            wifi_ask: None,
            wifi_show: false,
            wifi_open: None,
            wifi_forget: None,
            switch: vec![],
            pointed: None,
            monitor: 0,
            main: 0,
            bars: vec![],
            displays: vec![],
            only: None,
            size: None,
            told_on: None,
            claude_ready: false,
            hooked: false,
            works: vec![],
            ended: Default::default(),
            fresh: vec![],
            projects: vec![],
            autostart: false,
            installed: false,
            settings_at: (0.0, 0.0),
        }
    }
    /// Whether things move, or are where they belong at once.
    pub fn moves(&self) -> bool {
        match self.cfg.look.animations {
            Animations::Windows => self.look.animations,
            Animations::On => true,
            Animations::Off => false,
        }
    }
    /// Whether to go easy on the battery: calm, with the wallpaper as glass, and nothing that keeps moving.
    pub fn saving(&self) -> bool {
        match self.cfg.look.saving {
            Saving::Windows => self.saver != 0,
            Saving::Always => true,
            Saving::Never => false,
        }
    }
    /// The colours for everything.
    pub fn colour(&mut self, dark: bool, accent: Color) {
        if let Some(c) = self.contrast {
            self.pal = Palette::contrast(c);
            return;
        }
        let look = &self.cfg.look;
        self.pal = Palette::new(dark, accent, look.tint);
        let line = match look.border {
            Border::Normal => return,
            Border::Clear if dark => Color::WHITE.alpha(0.45),
            Border::Clear => Color::BLACK.alpha(0.30),
            Border::Off => Color::WHITE.alpha(0.0),
        };
        self.pal.rim = (line, line.alpha(line.a * 0.6));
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
    /// The day weeks begin with: 0 = Monday … 6 = Sunday.
    pub fn first_day(&self) -> usize {
        use smooth_core::config::Week;
        match self.cfg.general.week {
            Week::Auto => self.week,
            Week::Monday => 0,
            Week::Saturday => 5,
            Week::Sunday => 6,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// Whether dots stand for what is typed here.
    pub fn masked(&self, f: Field) -> bool {
        f == Field::WifiPassword && !self.wifi_show
    }
    /// The time at `secs` as the bar shows it.
    pub fn bar_clock(&self, secs: i64) -> String {
        if self.cfg.status.seconds {
            smooth_core::date::clock_seconds(secs, self.h24())
        } else {
            self.clock(smooth_core::date::minutes(secs))
        }
    }
    /// A day in the calendar that months go by. `None` for the Gregorian one, about which nobody needs to be asked.
    fn dated(&self, day: Date) -> Option<Rc<Day>> {
        let of = self.cfg.general.calendar;
        (of != Calendar::Gregorian).then(|| os::calendars::day(of, day))?
    }
    /// And in the second one, if there is one.
    pub fn second(&self, day: Date) -> Option<Rc<Day>> {
        let of = self.cfg.general.second_calendar;
        (of != self.cfg.general.calendar).then(|| os::calendars::day(of, day))?
    }
    /// `24`, `Thursday, December 24` and `December 2026`, in the calendar in use.
    pub fn day_number(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| day.d.to_string(), |d| d.number.clone())
    }
    pub fn long_date(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| i18n::long_date(day), |d| i18n::weekday_and_day(day.weekday(), &d.number, &d.month))
    }
    pub fn month_year(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| i18n::month_year(day), |d| i18n::month_and_year(&d.title, &d.year))
    }
    /// The first day of the month a day is in, and how many days that has.
    pub fn month_of(&self, day: Date) -> (Date, i64) {
        calendars::month(day, |d| self.dated(d)?.number.parse().ok()).unwrap_or((Date::new(day.y, day.m, 1), day.month_len() as i64))
    }
    /// Today as the bar would show it.
    pub fn bar_date(&self, how: DateShows) -> String {
        let (day, d) = (self.today(), smooth_core::i18n::weekday_alone(self.today().weekday()));
        // Windows writes a date in the calendar of the region, which may be another one.
        let short = || self.dated(day).map_or_else(|| os::util::short_date(day), |d| d.digits.clone());
        match how {
            DateShows::Day => format!("{d} {}", self.day_number(day)),
            DateShows::Windows => short(),
            DateShows::Full => format!("{d} {}", short()),
            DateShows::Off => String::new(),
        }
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
        let key = self.profile(key).map_or(key, |p| if p.icon.is_empty() { &p.app } else { &p.icon });
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The picture for an app: the one chosen for it, or its own as long as that one is not there.
    pub fn app_icon(&self, id: &str) -> Option<Rc<Bitmap>> {
        self.cfg.bar.icons.get(id).and_then(|p| self.icon(p)).or_else(|| self.icon(id))
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        self.sender_of(&n.aumid, &n.app)
    }
    /// Is nothing to be said about it?
    pub fn mutes(&self, n: &os::notify::Note) -> bool {
        let muted = &self.cfg.alerts.muted;
        muted.contains(&n.aumid) || !muted.is_empty() && muted.contains(&self.sender(n))
    }
    pub fn sender_of(&self, id: &str, name: &str) -> String {
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).to_string()
    }
    /// The list of notifications on that tab: the newest of each sender with the others behind it. With one sender there is
    /// nothing to keep apart, and messages from chats are all there, one below the other.
    pub fn note_rows(&self, t: Tab) -> Vec<NoteRow> {
        let row = |i| NoteRow { i, behind: vec![], group: None, open: false };
        let on: Vec<usize> = (0..self.notes.len()).filter(|i| self.tab_of(&self.notes[*i]) == t).collect();
        if t != Tab::Notes {
            return on.into_iter().map(row).collect();
        }
        let from: Vec<_> = on.iter().map(|i| &self.notes[*i]).map(|n| format!("{}\n{}\n{}", self.sender(n), n.app, n.source.as_deref().unwrap_or(""))).collect();
        let groups = smooth_core::toast::groups(&from);
        if groups.len() < 2 {
            return on.into_iter().map(row).collect();
        }
        let mut out = vec![];
        for g in groups {
            let key = &from[g[0]];
            let open = self.unfolded.as_ref() == Some(key);
            let behind = g[1..].iter().map(|i| self.notes[on[*i]].id).collect();
            out.push(NoteRow { behind, group: (g.len() > 1).then(|| key.clone()), open, ..row(on[g[0]]) });
            if open {
                out.extend(g[1..].iter().map(|i| NoteRow { open, ..row(on[*i]) }));
            }
        }
        out
    }
    /// Is `filed` what Windows made of `balloon`, a message that came with a tray icon? Another app with the same words
    /// is not meant; a sender that is no app has no name to borrow.
    pub fn same_message(&self, balloon: &os::notify::Note, filed: &os::notify::Note) -> bool {
        let from = self.sender(filed);
        (&balloon.title, &balloon.body) == (&filed.title, &filed.body) && (balloon.at - filed.at).abs() <= 5 && (from == self.sender(balloon) || self.app(&from).is_none())
    }
    /// The app a program is part of, or else the program itself.
    pub fn app_of(&self, exe: String) -> String {
        let apps: Vec<(&str, &str)> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        smooth_core::tasks::match_app("", &exe, &apps).map_or(exe, |i| self.apps[i].id.clone())
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        if let Some(p) = self.profile(id) {
            return p.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    /// The profile of a browser that a button stands for, if it is one without a shortcut on the taskbar.
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id).or_else(|| self.cfg.bar.profiles.get(id))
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
    pub fn start_pins(&self) -> StartPins {
        self.cfg.bar.start_pins.clone().unwrap_or_else(|| StartPins::from_bar(&self.pins()))
    }
    pub fn start_folder(&self) -> Option<&Folder> {
        self.cfg.bar.start_pins.as_ref()?.folder(self.start_folder?)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let on = self.cfg.bar.apps_on;
        self.bars.len() > 1 && (on == AppsOn::Own || on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// Whether a window counts as being on a screen. Those on a screen without a bar are with the main one, or no bar had them.
    fn belongs(&self, w: &os::wins::Win, monitor: isize) -> bool {
        w.monitor == monitor || monitor == self.main && !self.bars.contains(&w.monitor)
    }
    /// The screens that can differ from each other. One alone follows the settings for all of them.
    pub fn choice(&self) -> &[Display] {
        if self.cfg.bar.all_screens && self.displays.len() > 1 {
            &self.displays
        } else {
            &[]
        }
    }
    pub fn only(&self) -> Option<&Display> {
        self.choice().iter().find(|d| Some(&d.key) == self.only.as_ref())
    }
    /// What the settings call a screen.
    fn key(&self, monitor: isize) -> &str {
        self.choice().iter().find(|d| d.monitor == monitor).map_or("", |d| &d.key)
    }
    pub fn hide_on(&self, monitor: isize) -> Hide {
        self.cfg.bar.hide_on(self.key(monitor))
    }
    /// The islands of a screen, from left to right.
    pub fn islands_on(&self, monitor: isize) -> impl Iterator<Item = Island> + '_ {
        let key = self.key(monitor);
        self.cfg.bar.islands().filter(move |i| self.cfg.bar.is_on(*i, key))
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        let all = self.apps_on(monitor);
        if self.cfg.bar.several == Several::Apart {
            smooth_core::tasks::apart(all, &self.opened)
        } else {
            all
        }
    }
    /// The window that a button stands for, if each has its own.
    pub fn one(&self, t: &Task) -> Option<&os::wins::Win> {
        let w = t.windows.first().filter(|_| self.cfg.bar.several == Several::Apart)?;
        self.wins.iter().find(|x| x.hwnd == *w)
    }
    /// The picture on the bar that a window of an app has: that of the app, or one of its own.
    pub fn icon_of(&self, id: &str, window: isize) -> String {
        if self.cfg.bar.several == Several::Apart {
            format!("{id}#{window}")
        } else {
            id.to_string()
        }
    }
    /// The pinned tray icons, as they would be if the one on the pointer were let go now.
    pub fn tray_pins(&self) -> Vec<usize> {
        let mut bar = std::borrow::Cow::Borrowed(&self.cfg.bar);
        if let Some(d) = self.tray_drag.as_ref().filter(|d| d.to != TrayDrop::Keep) {
            d.pins(bar.to_mut());
        }
        let of = |key: &String| (0..self.tray.len()).filter(|i| self.tray[*i].available() && self.tray[*i].pin_key == *key).collect::<Vec<_>>();
        bar.tray_pins.iter().flat_map(of).collect()
    }
    /// The names of the graphics cards. Two of the same model cannot be told apart.
    pub fn cards(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.stats.gpus.iter().map(|g| g.name.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
    /// All tray icons somebody wants to see, in their order for the panels.
    pub fn tray_icons(&self) -> Vec<usize> {
        let bar = &self.cfg.bar;
        let mut all: Vec<usize> = (0..self.tray.len()).filter(|i| self.tray[*i].available() && !bar.tray_hidden.contains(&self.tray[*i].pin_key)).collect();
        all.sort_by_key(|i| bar.tray_order.iter().position(|k| *k == self.tray[*i].pin_key).unwrap_or(usize::MAX));
        if let Some(TrayDrag { key, to: TrayDrop::Among(there), .. }) = &self.tray_drag {
            let at = |k: &String| all.iter().position(|i| self.tray[*i].pin_key == *k);
            if let (Some(from), Some(to)) = (at(key), at(there)) {
                smooth_core::layout::move_item(&mut all, from, to);
            }
        }
        all
    }
    /// The apps of one screen.
    pub fn apps_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && self.belongs(w, monitor)))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    /// Whether somebody who points at this app gets to see its windows.
    pub fn previewed(&self, id: &str, monitor: isize) -> bool {
        let n = self.windows_on(id, monitor).len();
        match self.cfg.bar.previews {
            Previews::Always => n > 0,
            Previews::Several => n > 1,
            Previews::Never => false,
        }
    }
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id) && !self.away.contains(&w.hwnd)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| self.belongs(w, monitor)).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// Of the small things that change the pill says only the last one.
    pub fn hush(&mut self) {
        (self.volume_until, self.light, self.hint, self.keyboard_until) = (None, None, None, None);
    }
    /// The music, if the pill is to show it.
    pub fn music(&self) -> Option<&os::media::Track> {
        self.track.as_ref().filter(|t| self.heard(t))
    }
    fn heard(&self, t: &os::media::Track) -> bool {
        self.cfg.pill.music && !self.cfg.pill.quiet.contains(&t.app)
    }
    /// The number of the line that is being sung.
    pub fn line(&self) -> Option<usize> {
        lyrics::line_at(self.lyrics.as_ref()?, self.music()?.now())
    }
    /// Is this a screen that tells about what is new?
    pub fn tells(&self, monitor: isize) -> bool {
        self.told_on.is_none_or(|m| m == monitor)
    }
    /// The corner of that screen that has a card for the newest notification now.
    pub fn card(&self, monitor: isize) -> Option<Corner> {
        let there = self.tells(monitor) && self.toast.as_ref().is_some_and(|t| t.until > Instant::now());
        Some(self.cfg.alerts.card).filter(|c| there && *c != Corner::Off)
    }
    /// What the pill of that screen shows.
    pub fn pill(&self, monitor: isize) -> Pill {
        let now = Instant::now();
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if self.light.is_some_and(|l| l.1 > now) {
            Pill::Light
        } else if self.keyboard_until.is_some_and(|t| t > now) && self.keyboard.layout().is_some() {
            Pill::Keyboard
        } else if self.hint.as_ref().is_some_and(|h| h.until > now) {
            Pill::Hint
        } else {
            self.pill_below(monitor)
        }
    }
    /// What it shows when that moment is over.
    pub fn pill_below(&self, monitor: isize) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now && self.tells(monitor) && self.cfg.alerts.card == Corner::Off);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if let Some(left) = self.off.and_then(|o| o.last) {
            Pill::Off(left)
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.tells(monitor) && self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.music().is_some() && self.song_until.is_some_and(|t| t > now) {
            Pill::Media
        } else {
            self.pill_rest()
        }
    }
    /// What it shows when nothing has just happened. That can last for hours.
    pub fn pill_rest(&self) -> Pill {
        if self.timer.is_some() {
            Pill::Timer
        } else if let Some((start, title)) = self.next_event().filter(|e| self.near(e.0)) {
            // Music has to stand back for it.
            Pill::Next(start, title.into())
        } else if self.music().is_some_and(|t| t.playing || self.keys.is_some_and(|k| k.hold)) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.music().is_some() && self.gives_way().is_none_or(|t| t > Instant::now()) {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// Between two songs Windows reports a pause, or nothing at all, for a moment. Whether that is worth waiting for: the
    /// pill would show something else in between. `open`: somebody is looking at the button, which must answer at once.
    pub fn between_songs(&self, next: Option<&os::media::Track>, open: bool) -> bool {
        let Some(now) = &self.track else { return false };
        let Some(next) = next else { return true };
        !open && now.playing && !next.playing && now.app == next.app && (self.next_event().is_some() || !self.busy_agents().is_empty())
    }
    /// How long the pill shows what has become of the music, if that is news.
    pub fn song_news(&self, next: Option<&os::media::Track>) -> Option<Duration> {
        let (was, is) = (self.track.as_ref()?, next.filter(|t| self.cfg.home.new_songs && self.heard(t))?);
        if (&was.title, &was.artist, &was.app) != (&is.title, &is.artist, &is.app) {
            is.playing.then_some(Duration::from_millis(2500))
        } else {
            (was.playing != is.playing).then_some(Duration::from_millis(1500))
        }
    }
    /// When silent music leaves the pill to what the user has chosen to see there. The greeting has always waited for its end.
    pub fn gives_way(&self) -> Option<Instant> {
        self.silent.filter(|_| self.cfg.pill.at_rest != AtRest::Greeting).map(|t| t + SILENCE)
    }
    /// What the pill of an upright bar tells in full once, and then in short. `None`: nothing, or something that says so itself.
    pub fn pill_news(&self) -> Option<String> {
        match self.pill_rest() {
            Pill::Timer => self.timer.as_ref().map(|t| format!("timer{}{}", t.focus, t.total)),
            Pill::Agents => self.busy_agents().first().map(|a| format!("{}{}", a.id, a.phase.waits())),
            Pill::Next(start, title) => Some(format!("{start}{title}")),
            Pill::Media => Some("music".into()),
            _ => None,
        }
    }
    /// Whether the pill of an upright bar lies down over the windows to say all it has to say. What goes on for longer has
    /// done so when it was new, and does it again while it is pointed at.
    pub fn pill_lies(&self, monitor: isize) -> bool {
        let (what, now) = (self.pill(monitor), Instant::now());
        let news = [self.told_until, self.song_until.filter(|_| what == Pill::Media)].into_iter().flatten().any(|t| t > now);
        let more = what != self.pill_rest() || news || self.keys.is_some_and(|k| k.monitor == monitor);
        self.cfg.bar.edge.upright() && what != Pill::Idle && more && self.no_place.get() != Some(monitor)
    }
    /// Whether the pill stays off the bar, as it has nothing to say.
    pub fn pill_away(&self, monitor: isize) -> bool {
        self.cfg.pill.at_rest == AtRest::Nothing && self.pill(monitor) == Pill::Idle
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.app_by(Maker::T3)
    }
    /// The app agents of this kind belong to. One that is a command in a terminal has none.
    pub fn app_by(&self, by: Maker) -> Option<&os::apps::App> {
        by.apps().iter().find_map(|n| self.apps.iter().find(|a| a.name.starts_with(n)))
    }
    /// The window an agent works in, if it is known which processes run it: an app of its own, or the terminal.
    pub fn window(&self, a: &Agent) -> Option<&os::wins::Win> {
        a.within.iter().find_map(|p| self.wins.iter().find(|w| w.pid == *p))
    }
    /// The app that stands for an agent.
    pub fn program(&self, a: &Agent) -> Option<&os::apps::App> {
        self.app_by(a.by).or_else(|| self.app(self.owner.get(&self.window(a)?.hwnd)?))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() {
            all().filter(|a| a.phase == Phase::Working && self.cfg.alerts.of(a.by) == Agents::All).collect()
        } else {
            waiting
        }
    }
    /// What an app wears on its icon: the picture of its first window that has one, or else its number.
    pub fn badge(&self, t: &Task) -> Option<Badge> {
        if !self.cfg.bar.badges {
            return None;
        }
        let number = |id: &str| self.numbers.get(&id.to_lowercase()).cloned();
        let of_window = || self.wins.iter().filter(|w| t.windows.contains(&w.hwnd)).find_map(|w| number(&w.aumid));
        let picture = t.windows.iter().find_map(|w| self.badges.get(w)).cloned();
        picture.map(Badge::Picture).or_else(|| number(&t.id).or_else(of_window).map(Badge::Number))
    }
    /// How far an app is with something; of several windows the one that will take longest.
    pub fn progress(&self, t: &Task) -> Option<os::tray::Progress> {
        t.windows.iter().filter_map(|w| self.progress.get(w)).filter(|_| self.cfg.bar.badges).min_by_key(|p| p.percent).copied()
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        let here = |a: &Agent| match a.within[..] {
            [] => !t.windows.is_empty() && self.app_by(a.by).is_some_and(|p| p.id == t.id),
            _ => self.window(a).is_some_and(|w| t.windows.contains(&w.hwnd)),
        };
        self.blinking.contains_key(&t.id) || t.windows.iter().any(|w| self.attention.contains(w)) || self.agents.iter().flatten().any(|a| a.phase.waits() && here(a))
    }
    /// Does any of those on the bar there, or one that only has an icon in the notification area?
    pub fn alerts(&self, monitor: isize) -> bool {
        !self.blinking.is_empty() || self.tasks_on(monitor).iter().any(|t| self.alert(t))
    }
    /// In the last half hour before something begins, until it does.
    fn near(&self, start: i64) -> bool {
        (self.now + 1..=self.now + 1800).contains(&start)
    }
    /// Whether the pill shows something that is about to begin.
    pub fn soon(&self, monitor: isize) -> bool {
        matches!(self.pill(monitor), Pill::Next(start, _) if self.near(start))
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
        match &self.ended.unseen[..] {
            [] => {}
            [e] => return Rest::Ended(1, Some((e.who, e.failed))),
            all => return Rest::Ended(all.len(), None),
        }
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
    /// The address of the video call that starts then, once it is time to go there.
    pub fn call(&self, start: i64) -> Option<&String> {
        self.events.iter().filter(|e| e.start == start && start - self.now <= 600).map(|e| &e.meet).find(|m| !m.is_empty())
    }
    /// What there is on one day: events of the calendars, and own ones with their numbers.
    fn planned(&self, day: Date) -> (impl Iterator<Item = &Event>, impl Iterator<Item = (usize, &OwnEvent)>) {
        let (a, b) = (day.at(0), day.add(1).at(0));
        (self.events.iter().filter(move |e| e.start < b && e.end.max(e.start + 1) > a), self.own.iter().enumerate().filter(move |(_, e)| e.start >= a && e.start < b))
    }
    /// The colours of them, for the dots under a day; `None` is the usual one. Not more than `most`.
    pub fn colours(&self, day: Date, most: usize) -> Vec<Option<Color>> {
        let (events, own) = self.planned(day);
        events.map(|e| e.color).chain(own.map(|_| None)).chain(self.due(day).map(|_| None)).take(most).collect()
    }
    /// The tasks of Google for a day. Those of today are on the list of things to do.
    fn due(&self, day: Date) -> impl Iterator<Item = &smooth_core::google_tasks::Task> {
        self.tasks_of_google.list.iter().filter(move |t| t.due == Some(day) && (day != self.today() || !self.cfg.home.todo))
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let (events, own) = self.planned(day);
        let mut v: Vec<_> = events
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
        v.extend(own.map(|(i, e)| Entry { start: e.start, end: e.start, title: e.title.clone(), own: Some(i), ..Default::default() }));
        v.extend(self.due(day).map(|t| Entry { start: a, end: b, title: t.title.clone(), link: t.link.clone(), task: Some((t.id.clone(), t.done)), ..Default::default() }));
        v.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
        v
    }
    /// The day so many leaves of the calendar further: months when a `whole` one is open, otherwise weeks.
    pub fn leaf(&self, n: i64, whole: bool) -> Date {
        if whole {
            calendars::further(self.day, n, |d| self.dated(d)?.number.parse().ok()).unwrap_or_else(|| self.day.add_months(n as i32))
        } else {
            self.day.add(n * 7)
        }
    }
    /// The one on show first: it may know about a tray icon.
    pub fn note(&self, id: u32) -> Option<&os::notify::Note> {
        self.toast.iter().map(|t| &t.note).chain(&self.notes).find(|n| n.id == id)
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
        match self.field {
            Some(Field::Work) => smooth_core::hours::meant(self.draft(Field::Work), &self.clients()),
            Some(Field::Ask) => smooth_core::works::meant(self.draft(Field::Ask), &self.projects.iter().map(|p| p.name.clone()).collect::<Vec<_>>()),
            _ => vec![],
        }
    }
    /// The day on show, or its week: where it begins and how many days it has.
    pub fn work_span(&self, week: bool) -> (Date, i64) {
        if week {
            (self.day.week_start(self.first_day()), 7)
        } else {
            (self.day, 1)
        }
    }
    /// The tab a notification is on. Without one for chats or agents theirs are with the others.
    fn tab_of(&self, n: &os::notify::Note) -> Tab {
        match n.chat {
            Some(_) if self.cfg.home.chats => Tab::Chats,
            None if self.cfg.works.tab && Who::speaks(&n.app, &n.aumid).is_some() => Tab::Agents,
            _ => Tab::Notes,
        }
    }
    /// The notifications on one of the tabs that have some.
    pub fn notes_on(&self, t: Tab) -> impl Iterator<Item = &os::notify::Note> {
        self.notes.iter().filter(move |n| self.tab_of(n) == t)
    }
    /// The app of Claude or Antigravity, if it is installed.
    pub fn app_behind(&self, who: Who) -> Option<&os::apps::App> {
        self.apps.iter().filter(|a| who != Who::Other && a.name.starts_with(who.name())).min_by_key(|a| a.name.len())
    }
    /// How many messages from chats wait; `None` if they have no tab.
    pub fn chats(&self) -> Option<usize> {
        let h = &self.cfg.home;
        (h.notifications && h.chats).then(|| self.notes_on(Tab::Chats).count())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    fn with(apps: Vec<os::apps::App>) -> State {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.apps = apps;
        st
    }
    #[test]
    fn movement_and_saving_follow_windows_unless_told_otherwise() {
        let mut st = with(vec![]);
        for windows in [true, false] {
            (st.look.animations, st.saver) = (windows, if windows { 2 } else { 0 });
            let mut now = |a, s| {
                (st.cfg.look.animations, st.cfg.look.saving) = (a, s);
                (st.moves(), st.saving())
            };
            assert_eq!(now(Animations::Windows, Saving::Windows), (windows, windows));
            assert_eq!(now(Animations::On, Saving::Always), (true, true));
            assert_eq!(now(Animations::Off, Saving::Never), (false, false));
        }
    }
    #[test]
    fn an_app_keeps_its_own_icon_until_the_chosen_one_is_there() {
        let mut st = with(vec![]);
        st.cfg.bar.icons.insert("app".into(), "chosen.png".into());
        let (own, chosen) = (Bitmap::new(1, 1, vec![0; 4]), Bitmap::new(1, 1, vec![255; 4]));
        st.icons.borrow_mut().insert("app".into(), Some(own.clone()));
        assert!(Rc::ptr_eq(&st.app_icon("app").unwrap(), &own));
        assert!(st.wanted.borrow().contains("chosen.png"));
        for (file, seen) in [(None, &own), (Some(chosen.clone()), &chosen)] {
            st.icons.borrow_mut().insert("chosen.png".into(), file);
            assert!(Rc::ptr_eq(&st.app_icon("app").unwrap(), seen));
        }
    }
    #[test]
    fn a_program_is_not_taken_for_an_app_without_one() {
        let app = |id: &str, target: &str| os::apps::App { id: id.into(), target: target.into(), ..Default::default() };
        let st = with(vec![app("Store!App", ""), app("Maker.Game", r"C:\Game\GameLauncher.exe")]);
        for (exe, id) in [("", ""), (r"C:\Game\Bin\Game.exe", "Maker.Game"), (r"C:\Other\o.exe", r"C:\Other\o.exe")] {
            assert_eq!(st.app_of(exe.into()), id);
        }
    }
    #[test]
    fn a_message_is_known_again_by_its_words_and_its_sender() {
        let mut st = with(["Mail", "Chat"].map(|id| os::apps::App { id: id.into(), name: id.into(), ..Default::default() }).into());
        let note = |id, aumid: &str, body: &str, at| os::notify::Note {
            id,
            app: String::new(),
            aumid: aumid.into(),
            title: "Hi".into(),
            body: body.into(),
            at,
            face: None,
            click: None,
            source: None,
            asks: false,
            tray: None,
            chat: None,
        };
        let balloon = note(0, "Mail", "there", 100);
        let filed = [note(1, "Mail", "there", 101), note(2, "Some.Program", "there", 100), note(3, "Chat", "there", 100), note(4, "Mail", "you", 100), note(5, "Mail", "there", 90)];
        assert_eq!(filed.map(|n| st.same_message(&balloon, &n)), [true, true, false, false, false]);
        // An app is quiet with all of its senders, and one that is in no list goes by its own name.
        st.cfg.alerts.muted = vec!["Mail".into(), "Some.Program".into()];
        assert_eq!(["Mail", "Mail.Work", "Some.Program", "Chat"].map(|a| st.mutes(&note(1, a, "", 0))), [true, true, true, false]);
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        (st.main, st.bars) = (1, vec![1, 2]);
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
        // Nor may a window on a screen without a bar go missing.
        st.wins.push(os::wins::Win { hwnd: 13, title: "x".into(), aumid: "c".into(), exe: String::new(), pid: 1, minimized: false, monitor: 3 });
        st.owner.insert(13, "c".into());
        st.tasks.push(task("c", &[13], false));
        assert_eq!((shown(&st, 1), shown(&st, 2), windows(&st, "c", 1)), ("pin0 a1 b1 c1".into(), "a1".into(), vec![13]));
        // With a single bar nothing is left out.
        st.bars = vec![1];
        assert_eq!(shown(&st, 1), "pin0 a2 b1 c1");
        st.cfg.bar.several = Several::Apart;
        st.opened = vec![11, 10];
        assert_eq!(shown(&st, 1), "pin0 a1 a1 b1 c1");
        assert_eq!(st.tasks_on(1).iter().filter_map(|t| st.one(t)).map(|w| w.hwnd).collect::<Vec<_>>(), [11, 10, 12, 13]);
    }
    #[test]
    fn screens_are_told_apart() {
        let m = |id, n: u8, x| os::util::Monitor { id, name: format!(r"\\.\DISPLAY{n}"), x, y: 0, w: 1920, h: 1080, scale: 1.0, primary: id == 1 };
        let all = [m(1, 1, 0), m(2, 2, -1920), m(3, 3, 1920), m(4, 4, 3840), m(5, 5, 5760)];
        let name = |n: u8, path: &str, label: &str| (format!(r"\\.\DISPLAY{n}"), os::util::MonitorName { path: path.into(), label: label.into() });
        let names = HashMap::from([name(1, "p1", "Desk"), name(2, "p2", "Desk"), name(3, "p3", ""), name(4, "twin", "Glasses"), name(5, "twin", "Remote")]);
        let v = Display::list(&all, &names);
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Desk (2)", "Desk (1)", "Screen 3", "Glasses", "Remote"]);
        assert_eq!(v.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3", r"\\.\DISPLAY4", r"\\.\DISPLAY5"]);
    }
    #[test]
    fn what_is_said_of_one_screen_counts_beside_others() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let display = |monitor, key: &str| Display { monitor, key: key.into(), name: key.into() };
        st.displays = vec![display(1, "desk"), display(2, "tv")];
        st.cfg.bar.on_screen("tv", |s| (s.hide, s.without) = (Some(Hide::Always), vec![Island::Status]));
        st.only = Some("tv".into());
        assert_eq!((st.hide_on(1), st.hide_on(2), st.only().map(|d| d.monitor)), (Hide::Never, Hide::Always, Some(2)));
        assert_eq!((st.islands_on(1).count(), st.islands_on(2).count()), (7, 6));
        // Alone, a screen without a clock would be the only one there is.
        st.displays.remove(0);
        assert_eq!((st.hide_on(2), st.islands_on(2).count(), st.only()), (Hide::Never, 7, None));
    }
    #[test]
    fn the_calendar_turns_by_what_it_shows() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.day = Date::new(2026, 1, 31);
        assert_eq!(st.leaf(-1, false), Date::new(2026, 1, 24));
        assert_eq!([st.leaf(1, true), st.leaf(-2, true)], [Date::new(2026, 2, 28), Date::new(2025, 11, 30)]);
        assert_eq!(st.month_of(st.day), (Date::new(2026, 1, 1), 31));
        // The months of Iran begin between ours: this is 31 Ordibehesht, and Mehr has only 30 days.
        st.cfg.general.calendar = Calendar::Persian;
        st.day = Date::new(2026, 5, 21);
        assert_eq!((st.month_of(st.day), st.day_number(st.day).as_str()), ((Date::new(2026, 4, 21), 31), "31"));
        assert_eq!([st.leaf(1, true), st.leaf(5, true), st.leaf(1, false)], [Date::new(2026, 6, 21), Date::new(2026, 10, 22), Date::new(2026, 5, 28)]);
        // The same one twice says nothing.
        st.cfg.general.second_calendar = Calendar::Persian;
        assert_eq!(st.second(st.day), None);
    }
    #[test]
    fn a_stale_notification_click_cannot_open_a_different_toast() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = |id| os::notify::Note {
            id,
            app: String::new(),
            aumid: String::new(),
            title: String::new(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
            chat: None,
        };
        st.notes.push(note(1));
        st.toast = Some(Toast { note: note(2), until: Instant::now(), to: To::Sender });
        assert_eq!(st.note(1), Some(&note(1)));
        assert_eq!(st.note(2), Some(&note(2)));
        st.notes.clear();
        assert_eq!(st.note(1), None);
    }
    #[test]
    fn news_is_told_on_one_screen_or_on_all() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let until = Instant::now() + Duration::from_secs(60);
        st.code = Some(Code { digits: "482913".into(), from: "Bank".into(), copied: false, until });
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Code, Pill::Code]);
        st.told_on = Some(2);
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Idle, Pill::Code]);
        // The volume belongs to whoever turns it, wherever they look.
        st.volume_until = Some(until);
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Volume, Pill::Volume]);
    }
    #[test]
    fn a_stopwatch_counts_up_and_never_ends() {
        let mut t = Timer::up(Duration::from_secs(75));
        assert_eq!((t.shown().0.as_str(), t.over()), ("1:15", false));
        t.paused = Some(Duration::from_secs(90));
        t.go_on();
        assert_eq!((t.shown().0.as_str(), t.paused), ("1:30", None));
        assert!(Timer { ends: Instant::now(), ..Timer::new(60, false) }.over());
    }
    #[test]
    fn news_is_in_the_pill_or_on_a_card() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = os::notify::Note {
            id: 1,
            app: "a".into(),
            aumid: String::new(),
            title: "b".into(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
            chat: None,
        };
        st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
        assert!(st.pill(1) == Pill::Toast && st.card(1).is_none());
        st.cfg.alerts.card = Corner::TopRight;
        assert!(st.pill(1) == Pill::Idle && st.card(1) == Some(Corner::TopRight));
        st.told_on = Some(2);
        assert_eq!([st.card(1), st.card(2)], [None, Some(Corner::TopRight)]);
    }
    pub fn track(app: &str, playing: bool) -> os::media::Track {
        let (title, artist) = ("Northern Lights".into(), "The Quiet Hours".into());
        os::media::Track {
            app: app.into(),
            title,
            artist,
            cover: None,
            playing,
            position: 0.0,
            duration: 200.0,
            at: Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            source: Some(0),
            sources: 1,
        }
    }
    #[test]
    fn the_pill_of_an_upright_bar_lies_down_only_to_tell() {
        use smooth_core::config::Edge;
        let look = os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.track = Some(track("player", true));
        let soon = Some(Instant::now() + Duration::from_secs(60));
        st.volume_until = soon;
        assert!(!st.pill_lies(1), "it always does on the others");
        for edge in [Edge::Left, Edge::Right] {
            (st.cfg.bar.edge, st.volume_until) = (edge, soon);
            assert!(st.pill_lies(1) && st.pill_lies(2));
            // A panel is open there, on one of the screens.
            st.no_place.set(Some(1));
            assert!(!st.pill_lies(1) && st.pill_lies(2));
            (st.volume_until, st.no_place) = (None, Cell::new(None));
            assert!(!st.pill_lies(1), "music can go on for hours");
            st.told_until = soon;
            assert!(st.pill_lies(1));
            (st.told_until, st.keys) = (None, Some(Keys { monitor: 2, width: 200.0, hold: false }));
            assert!(!st.pill_lies(1) && st.pill_lies(2), "where it is pointed at");
            st.keys = None;
        }
        let playing = st.pill_news();
        assert!(playing.is_some());
        st.track = None;
        assert_eq!((st.pill_news(), st.pill_lies(1)), (None, false));
        assert_ne!(playing, st.pill_news());
    }
    #[test]
    fn the_pill_keeps_the_song_until_the_next_one() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        assert!(!st.between_songs(None, false));
        st.track = Some(track("a", true));
        let (paused, other) = (track("a", false), track("b", false));
        assert!(st.between_songs(None, false) && !st.between_songs(Some(&track("a", true)), false));
        assert!(!st.between_songs(Some(&paused), false), "the song stays in the pill anyway");
        st.now = Date::new(2026, 12, 24).at(14 * 60 + 30);
        st.own = vec![OwnEvent { title: "Dentist".into(), start: st.now + 600 }];
        assert!(st.between_songs(Some(&paused), false));
        assert!(!st.between_songs(Some(&paused), true) && !st.between_songs(Some(&other), false));
    }
    #[test]
    fn a_new_song_is_shown_for_a_moment_if_that_is_wanted() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let song = |title: &str, playing| os::media::Track { title: title.into(), ..track("a", playing) };
        let (a, b) = (song("One", true), song("Two", true));
        assert!(st.song_news(Some(&a)).is_none(), "it was already playing when Smooth began");
        st.track = Some(a.clone());
        assert!(st.song_news(Some(&b)).is_none(), "nobody asked for it");
        st.cfg.home.new_songs = true;
        assert!(st.song_news(Some(&b)).is_some() && st.song_news(Some(&song("One", false))).is_some());
        assert!(st.song_news(Some(&a)).is_none() && st.song_news(None).is_none());
        st.cfg.pill.quiet = vec!["a".into()];
        assert!(st.song_news(Some(&b)).is_none(), "the pill leaves this player out");
        st.cfg.pill.quiet.clear();
        st.timer = Some(Timer { ends: Instant::now(), total: 60, paused: None, focus: false });
        assert!(st.pill(0) == Pill::Timer);
        st.song_until = Some(Instant::now() + Duration::from_secs(9));
        assert!(st.pill(0) == Pill::Media);
    }
    #[test]
    fn music_that_is_left_out_is_not_in_the_pill() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("video", true));
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.quiet = vec!["video".into()];
        assert_eq!(st.pill(0), Pill::Idle);
        st.track = Some(track("songs", false));
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.music = false;
        assert_eq!(st.pill(0), Pill::Idle);
    }
    #[test]
    fn music_paused_in_the_pill_stays_there() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("player", false));
        st.events = vec![Event { title: "Dentist".into(), place: String::new(), start: st.now + 2400, end: st.now + 3000, all_day: false, color: None, link: String::new(), meet: String::new() }];
        assert!(matches!(st.pill(0), Pill::Next(..)));
        st.keys = Some(Keys { monitor: 1, width: 200.0, hold: true });
        assert_eq!(st.pill(0), Pill::Media);
        st.track = None;
        assert!(matches!(st.pill(0), Pill::Next(..)));
    }
    #[test]
    fn silent_music_gives_way_to_what_was_chosen() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("player", false));
        let ago = |s| Instant::now().checked_sub(Duration::from_secs(s));
        st.silent = ago(400);
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.at_rest = AtRest::Nothing;
        assert!(st.pill_away(0));
        st.silent = ago(20);
        assert_eq!((st.pill(0), st.pill_away(0)), (Pill::Media, false));
        st.track = None;
        assert!(st.pill_away(0));
        st.volume_until = Some(Instant::now() + Duration::from_secs(60));
        assert!(!st.pill_away(0));
    }
    #[test]
    fn previews_can_be_kept_for_apps_with_several_windows() {
        let mut st = with(vec![]);
        for (hwnd, app) in [(1, "one"), (2, "two"), (3, "two")] {
            st.owner.insert(hwnd, app.into());
            st.wins.push(os::wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized: false, monitor: 1 });
        }
        let mut shown = |p| {
            st.cfg.bar.previews = p;
            ["none", "one", "two"].map(|id| st.previewed(id, 1))
        };
        assert_eq!(shown(Previews::Always), [false, true, true]);
        assert_eq!(shown(Previews::Several), [false, false, true]);
        assert_eq!(shown(Previews::Never), [false; 3]);
    }
    #[test]
    fn an_app_wears_the_badge_of_one_of_its_windows() {
        let mut st = with(vec![]);
        let task = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: true };
        let b = Bitmap::new(1, 1, vec![255; 4]);
        st.badges.insert(11, b.clone());
        assert!(st.badge(&task("a", &[10, 11])) == Some(Badge::Picture(b)));
        assert!(st.badge(&task("a", &[10])).is_none() && st.badge(&task("a", &[])).is_none());
        // An app from the Store has a number instead, also without a window.
        st.numbers.insert("shop.chat_x!app".into(), "3".into());
        assert!(st.badge(&task("Shop.Chat_x!App", &[])) == Some(Badge::Number("3".into())));
        st.cfg.bar.badges = false;
        assert!(st.badge(&task("Shop.Chat_x!App", &[])).is_none() && st.badge(&task("a", &[11])).is_none(), "switched off");
    }
    #[test]
    fn an_app_shows_the_work_that_will_take_longest() {
        let mut st = with(vec![]);
        let at = |percent| os::tray::Progress { percent, pace: os::tray::Pace::Going };
        st.progress = [(2, at(98)), (3, at(12)), (9, at(5))].into();
        let mut of = |windows: &[isize], on| {
            st.cfg.bar.badges = on;
            st.progress(&Task { id: "a".into(), windows: windows.to_vec(), pinned: false }).map(|p| p.percent)
        };
        assert_eq!((of(&[1, 2, 3], true), of(&[1, 2], true), of(&[1], true), of(&[2], false)), (Some(12), Some(98), None, None));
    }
    #[test]
    fn a_pinned_profile_is_known_without_a_window() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let p = |name: &str, icon: &str| Profile { app: "B".into(), name: name.into(), icon: icon.into(), command: "b.exe".into() };
        st.cfg.bar.profiles.insert("B.2".into(), p("Work", r"C:\2.ico"));
        assert_eq!(st.app_name("B.2"), "Work");
        assert!(st.icon("B.2").is_none() && st.wanted.borrow().contains(r"C:\2.ico"), "its own picture is asked for");
        // An open window knows better.
        st.profiles.insert("B.2".into(), p("Renamed", ""));
        assert_eq!(st.app_name("B.2"), "Renamed");
        assert!(st.icon("B.2").is_none() && st.wanted.borrow().contains("B"));
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        assert_eq!(st.colours(d, 3).len(), 0);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, ..Default::default() }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].start, v[0].end), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
        st.own = (0..5).map(|h| OwnEvent { title: "x".into(), start: d.at(h * 60) }).collect();
        assert_eq!([st.colours(d, 3).len(), st.colours(d, 9).len(), st.colours(d.add(1), 3).len(), st.colours(d.add(2), 3).len()], [3, 6, 1, 0]);
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(0), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false, ..Default::default() }];
        assert_eq!(st.pill(0), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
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
            assert_eq!((st.soon(0), matches!(st.pill(0), Pill::Next(..))), (glows, shown), "{m}");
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
            source: Some(0),
            sources: 1,
        });
        for (m, glows) in [(14 * 60 + 20, false), (14 * 60 + 40, true), (15 * 60 + 1, false)] {
            st.now = d.at(m);
            assert_eq!((st.soon(0), st.pill(0) == Pill::Media), (glows, !glows), "{m}");
        }
    }
    #[test]
    fn the_bell_counts_only_what_its_tab_has() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = |id, chat| os::notify::Note {
            id,
            app: "x".into(),
            aumid: String::new(),
            title: String::new(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
            chat,
        };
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
        assert_eq!((st.pill(0), st.rest()), (Pill::Idle, Rest::Hello));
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
        assert_eq!((st.pill(0), st.rest()), (Pill::Idle, Rest::Event(d.at(15 * 60 + 30), "Call".into())));
        st.now = d.at(15 * 60);
        assert_eq!(st.pill(0), Pill::Next(d.at(15 * 60 + 30), "Call".into()));
    }
}
