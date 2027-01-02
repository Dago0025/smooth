//! The window that shows what is in a file: `smooth --look <file>`. It never takes the keyboard by itself, so the arrow
//! keys go on choosing files in the window it was opened from, and it shows whichever is chosen there. It says which
//! other keys it can use, and the keyboard hook of the bar sends it those.
//!
//! It is laid out like Quick Look of Arke, so that looking into a file is the same in both: a strip with the name, a
//! stage, and a strip with the keys and the place among the other files. The window is as large as what is in it needs,
//! unless the user has dragged an edge.
//!
//! Slow work happens on other threads; each answer carries the number of the question, and late ones are dropped.
use crate::deck;
use crate::ui::g;
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{readable, rgb, Color, Palette};
use smooth_core::config::{Config, FileManager, Theme};
use smooth_core::date::Date;
use smooth_core::dds;
use smooth_core::i18n::{self, long_date, plural, tr};
use smooth_core::look::{self as rules, clock, decode, extension, file_name, is_text, kind, same, svg_size, unchord, Ask, Habits, Kind, Zoom};
use smooth_core::mail::{self, Mail};
use smooth_core::markdown;
use smooth_core::slides::{self, Deck};
use smooth_core::table::{self, Table};
use smooth_core::zip::Zip;
use smooth_core::{rect, Rect};
use smooth_platform::comics::Comic;
use smooth_platform::image::Pixels;
use smooth_platform::look::{self, Facts, Guest, Item, Pdf, Place};
use smooth_platform::msi;
use smooth_platform::page::{Page, What};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{apps, image};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Controls::{SetWindowTheme, EM_POSFROMCHAR, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub const FLAG: &str = "--look";
const CLASS: PCWSTR = look::PREVIEW;
/// The name of a window that is closed, but has not let go of everything yet. No file is called that.
const LEAVING: &str = "|";
/// The strip with the name, the one with the keys, and the line around everything that resizes.
const HEAD: f32 = 48.0;
const FOOT: f32 = 44.0;
const EDGE: f32 = 6.0;
const BUTTON: f32 = 32.0;
const ROW: f32 = 30.0;
const GAP: f32 = 12.0;
/// Around a page on the stage, and below it where buttons float.
const PAD: f32 = 24.0;
const LOW: f32 = 56.0;
/// The buttons that float at the bottom of the stage, and the controls of a film there.
const PILL: f32 = 36.0;
const CONTROLS: f32 = 96.0;
/// The width of a text that is good to read.
const READ: f32 = 760.0;
/// The most of the stage for what could fill any window, such as a text or a web page.
const ROOM: (f32, f32) = (1280.0, 868.0);
/// A page is shown at most so many times as large as it is on paper, and no higher than this.
const PAPER: f32 = 1.6;
const TALL: f32 = 1100.0;
/// A letter in the box for text without a design, and a line of it.
const LETTERS: (f32, f32) = (7.7, 17.0);
/// The controls of a film go away when nobody has moved for this long.
const QUIET: Duration = Duration::from_secs(2);
/// Files that are only passed on the way to another one are not read: not before the arrow key has rested for this long.
const REST: Duration = Duration::from_millis(120);
/// More of a text, a list or a picture nobody needs to see at a glance.
const TEXT: usize = 2 << 20;
/// A table takes less room on the screen than its text, and is sorted as a whole.
const CELLS: usize = 16 << 20;
/// Presentations beyond this are left to others.
const DECK: usize = 400 << 20;
/// The strip with all slides, and one of them in it.
const STRIP: f32 = 156.0;
const SMALL: f32 = 128.0;
/// The same for pages, which are narrower. A window less wide than the last of these has no room for it.
const RAIL: f32 = 132.0;
const LEAF: f32 = 92.0;
const NARROW: f32 = 420.0;
/// How many small pages beyond those in view are kept, or still worth drawing.
const AROUND: usize = 40;
const ROWS: usize = 2000;
/// Files of an installer.
const PACKED: usize = 300;
/// Of a letter with all that is attached to it, in bytes.
const LETTER: usize = 100 << 20;
const PIXELS: u32 = 3840;
/// Textures come in powers of two.
const TEXELS: u32 = 4096;
/// No page is drawn larger.
const PAGE: f32 = 4096.0;

/// The window of the preview, if there is one.
pub fn window() -> Option<isize> {
    unsafe {
        let mut h = None;
        loop {
            h = Some(FindWindowExW(None, h, CLASS, None).ok().filter(|h| !h.is_invalid())?);
            let mut b = [0u16; 8];
            let n = h.map_or(0, |h| GetWindowTextW(h, &mut b));
            if b[..n.max(0) as usize] != LEAVING.encode_utf16().collect::<Vec<_>>()[..] {
                return h.map(id);
            }
        }
    }
}
/// Whether one is on its way out, so that there is no use in talking to it.
pub fn leaving() -> bool {
    unsafe { FindWindowW(CLASS, &HSTRING::from(LEAVING)).is_ok_and(|h| !h.is_invalid()) }
}

/// Show a file until the window is closed. If there is a preview already, it is asked instead.
pub fn run(path: &str, owner: Option<isize>) -> Result<()> {
    let path = std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or(path.into());
    let chosen = owner.is_some();
    let owner = owner.unwrap_or_else(look::front);
    if window().is_some_and(|h| crate::look::send(h, &Ask::Toggle(path.clone()), owner)) {
        return Ok(());
    }
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        // The compositor needs it for as long as the thread runs.
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let v = Viewer::new(owner)?;
        let h = v.window;
        // Then it is what is selected in that window, and whatever is selected there next is shown. Nothing is missed, even
        // if it changes before all of this is up.
        if chosen {
            v.tell(Some(&path));
        }
        v.follow();
        VIEWER.set(Some(v));
        with(|v| v.show(path));
        drain();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            // Keys work wherever the keyboard is in here, also in the box with the text.
            let ours = m.hwnd == hwnd(h) || IsChild(hwnd(h), m.hwnd).as_bool();
            if m.message == WM_KEYDOWN && ours {
                let held = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                let (k, ctrl, shift) = (m.wParam.0 as u16, held(VK_CONTROL), held(VK_SHIFT));
                if !held(VK_MENU) && wanted(k, ctrl, shift) {
                    push(Ev::Key(k, ctrl, shift));
                    continue;
                }
            }
            // The box with the text scrolls only while it has the keyboard, so it is done for it.
            if m.message == WM_MOUSEWHEEL && ours && m.hwnd != hwnd(h) && with(|v| matches!(v.view, View::Text(_))) == Some(true) {
                push(Ev::Wheel((m.wParam.0 >> 16) as i16 as i32, 0, 0, false, m.wParam.0 & 8 != 0));
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // Lets go of the file and of other programs before the parts of Windows that they need.
        VIEWER.take();
        // Without the farewell of the libraries: a page may still be drawn on another thread, and what draws it does not
        // take well to being unloaded in the middle of that.
        let _ = TerminateProcess(GetCurrentProcess(), 0);
        Ok(())
    }
}
/// The keys that mean something here. Whatever else is pressed goes to the text, if there is one.
fn wanted(k: u16, ctrl: bool, shift: bool) -> bool {
    let v = VIRTUAL_KEY(k);
    rules::wants(!0, k, ctrl, shift) || v == VK_ESCAPE || v == VK_RETURN && ctrl == shift || !ctrl && !shift && matches!(v, VK_SPACE | VK_BACK | VK_UP | VK_DOWN | VK_HOME | VK_END)
}

// What happens to the window. It is written down first and dealt with one at a time, as many calls to Windows come
// back with the next message before they are done.

enum Ev {
    Size,
    /// The user drags its edge.
    Own,
    /// It was let go of.
    Sized,
    /// The usual width again, or the usual height.
    Usual(bool),
    Dpi,
    Move(i32, i32),
    Leave,
    Press(i32, i32),
    Release,
    /// How far, where, whether it goes to the side, and whether Ctrl is held.
    Wheel(i32, i32, i32, bool, bool),
    /// With Ctrl, with Shift.
    Key(u16, bool, bool),
    Ask(Ask, isize),
    News,
    Tick(usize),
    Close,
}

thread_local! {
    static VIEWER: RefCell<Option<Viewer>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// How much of the strip at the top is buttons, from the right.
    static BUTTONS: Cell<f32> = const { Cell::new(0.0) };
    static FULL: Cell<bool> = const { Cell::new(false) };
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
}

/// `None` while something else is being dealt with.
fn with<T>(f: impl FnOnce(&mut Viewer) -> T) -> Option<T> {
    VIEWER.with(|v| v.try_borrow_mut().ok()?.as_mut().map(f))
}
fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(e));
    drain();
}
fn drain() {
    // Whoever is at it already will find it.
    while VIEWER.with(|v| v.try_borrow_mut().is_ok()) {
        let Some(e) = QUEUE.with_borrow_mut(|q| q.pop_front()) else { return };
        with(|v| v.event(e));
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match m {
            // All of the window is ours; the frame is only there to be dragged and for its shadow.
            WM_NCCALCSIZE if w.0 != 0 => {}
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_NCHITTEST => return LRESULT(part(h, x, y) as isize),
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => push(Ev::Size),
            WM_SIZING => push(Ev::Own),
            WM_EXITSIZEMOVE => push(Ev::Sized),
            WM_NCLBUTTONDBLCLK if matches!(w.0 as u32, HTLEFT | HTRIGHT | HTTOP | HTBOTTOM) => push(Ev::Usual(matches!(w.0 as u32, HTLEFT | HTRIGHT))),
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Dpi);
            }
            // A click here leaves the keyboard where it is, so that it goes on choosing files. One into the text takes it.
            WM_MOUSEACTIVATE => {
                let (x, y) = util::cursor();
                if WindowFromPoint(POINT { x, y }) == h {
                    return LRESULT(MA_NOACTIVATE as isize);
                }
                return DefWindowProcW(h, m, w, l);
            }
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                push(Ev::Move(x, y));
            }
            WM_MOUSELEAVE => push(Ev::Leave),
            WM_LBUTTONDOWN => {
                SetCapture(h);
                push(Ev::Press(x, y));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                push(Ev::Release);
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x, y };
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(h, &mut p);
                let by = (w.0 >> 16) as i16 as i32;
                let aside = m == WM_MOUSEHWHEEL;
                // With Shift (4) a wheel goes to the side. To the right is forward there and back here.
                push(Ev::Wheel(if aside { -by } else { by }, p.x, p.y, aside || w.0 & 4 != 0, w.0 & 8 != 0));
            }
            WM_TIMER => push(Ev::Tick(w.0)),
            WM_APP => push(Ev::News),
            WM_COPYDATA => {
                let d = &*(l.0 as *const COPYDATASTRUCT);
                let b = if d.lpData.is_null() { &[][..] } else { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
                let Some(a) = std::str::from_utf8(b).ok().and_then(Ask::read) else { return LRESULT(0) };
                let away = matches!(&a, Ask::Close) || matches!(&a, Ask::Toggle(p) if SHOWN.with_borrow(|s| same(s, p)));
                if away && VIEWER.with(|v| v.try_borrow_mut().is_err()) {
                    // Another program is still preparing its preview, and nobody wants to see it any more.
                    let _ = ShowWindow(h, SW_HIDE);
                    std::process::exit(0);
                }
                push(Ev::Ask(a, d.dwData as isize));
                return LRESULT(1);
            }
            WM_CLOSE => push(Ev::Close),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
/// What is under a point of the screen: an edge, the strip to move it by, or something of ours.
fn part(h: HWND, x: i32, y: i32) -> u32 {
    if FULL.get() {
        return HTCLIENT;
    }
    let (mut r, s) = (RECT::default(), SCALE.get());
    let _ = unsafe { GetWindowRect(h, &mut r) };
    let edge = (EDGE * s) as i32;
    let (l, t, rr, b) = (x < r.left + edge, y < r.top + edge, x >= r.right - edge, y >= r.bottom - edge);
    match (l, t, rr, b) {
        (true, true, ..) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, _, true, true) => HTBOTTOMRIGHT,
        (true, ..) => HTLEFT,
        (_, true, ..) => HTTOP,
        (_, _, true, _) => HTRIGHT,
        (.., true) => HTBOTTOM,
        _ if (y - r.top) as f32 >= HEAD * s => HTCLIENT,
        _ if (r.right - x) as f32 <= BUTTONS.get() * s => HTCLIENT,
        _ => HTCAPTION,
    }
}

// What comes from other threads.

enum News {
    Got(u64, Box<Answer>),
    Page(u64, usize, Option<Pixels>),
    /// A small one, for the strip.
    Leaf(u64, usize, Option<Pixels>),
    /// The pictures of a slide.
    Slide(u64, usize, Vec<(String, Pixels)>),
    /// Another window is in front.
    Front(isize),
    /// Something else was selected in the window this belongs to.
    Selected(String),
    /// Where the arrow keys have led.
    Stepped(Option<String>),
    /// A web page can be seen, or there is nothing here to show one with.
    Web(u64, bool),
    Opened(u64),
    Failed(u64),
    Place(u64, Option<Place>),
}
struct Answer {
    facts: Option<Facts>,
    icon: Option<Pixels>,
    got: Got,
}
enum Got {
    /// With the size it really has, and what else there is to say about it.
    Picture(Pixels, (u32, u32), String),
    Drawing(Vec<u8>, (f32, f32)),
    Pages(Pdf),
    /// With its first page.
    Comic(Comic, Pixels),
    List(Vec<Item>, usize),
    Media(MediaSource, bool, Option<Pixels>),
    /// The text, and whether there is more.
    Text(String, bool),
    /// The same with headings and tables, as the box for text wants it.
    Rich(String, bool),
    Table(Table, bool),
    /// Its address.
    Web(String),
    Mail(Box<Mail>),
    /// With the archive, for its pictures.
    Deck(Deck, Vec<u8>),
    Guest(GUID),
    /// Only what is known about it, with its icon or a small picture, and why.
    Card(Option<Pixels>, &'static str),
}
#[derive(Clone)]
struct Wire {
    tx: Sender<News>,
    window: isize,
}
impl Wire {
    fn send(&self, n: News) -> bool {
        self.tx.send(n).is_ok() && unsafe { PostMessageW(Some(hwnd(self.window)), WM_APP, WPARAM(0), LPARAM(0)) }.is_ok()
    }
}

/// Slow; runs on a thread of its own.
fn load(path: &str, tones: &Tones, source: bool, browser: bool) -> Answer {
    let facts = look::facts(path);
    let icon = facts.as_ref().and_then(|_| apps::icon(path, 48, !tones.pal.dark));
    let got = match &facts {
        None => Got::Card(None, tr("It cannot be opened")),
        // Looking would bring all of it here.
        Some(f) if f.online => Got::Card(apps::preview(path, 256), tr("Only online: open it to download it")),
        Some(f) => read(path, f, tones, source, browser).unwrap_or_else(|| Got::Card(apps::preview(path, 512), "")),
    };
    Answer { facts, icon, got }
}
/// `source`: web pages and letters as they are written. Without a `browser`, letters are shown without their shape.
fn read(path: &str, f: &Facts, tones: &Tones, source: bool, browser: bool) -> Option<Got> {
    let head = if f.folder { vec![] } else { look::head(path, 8192).ok()? };
    let guest = || look::handler(path).map(Got::Guest);
    let list = |r: Option<(Vec<Item>, usize)>| r.map(|(v, n)| Got::List(v, n));
    let words = || {
        let b = look::head(path, TEXT).ok()?;
        Some(Got::Text(decode(&b), f.size > b.len() as u64))
    };
    let picture = || image::upright(path, PIXELS).ok().map(|(p, s)| Got::Picture(p, s, String::new()));
    match kind(path, f.folder, &head) {
        Kind::Folder => list(look::folder(path, ROWS).ok()),
        // Windows knows few of them, but may know one that we do not.
        Kind::Picture if extension(path) == "dds" || head.starts_with(b"DDS ") => texture(path).or_else(picture),
        Kind::Picture => picture(),
        Kind::Vector => {
            let b = look::head(path, 20 << 20).ok()?;
            let size = svg_size(&decode(&b)).unwrap_or((512.0, 512.0));
            Some(Got::Drawing(b, size))
        }
        Kind::Pdf => Pdf::open(path).ok().map(Got::Pages).or_else(guest),
        k @ (Kind::Video | Kind::Sound) => Some(Got::Media(look::media(path).ok()?, k == Kind::Video, apps::preview(path, 512))),
        Kind::Comic => {
            let book = || {
                let c = Comic::open(path).ok()?;
                let first = c.page(0)?;
                Some(Got::Comic(c, first))
            };
            book().or_else(|| list(look::archive(path, ROWS).ok().filter(|a| a.1 > 0)))
        }
        Kind::Archive => list(look::archive(path, ROWS).ok().filter(|a| a.1 > 0)),
        Kind::Slides => {
            let b = (f.size <= DECK as u64).then(|| look::head(path, DECK).ok()).flatten();
            b.and_then(|b| Some(Got::Deck(slides::read(&b)?, b))).or_else(guest)
        }
        Kind::Table => {
            let b = look::head(path, CELLS).ok()?;
            let cut = f.size > b.len() as u64;
            let t = table::read(&decode(&b), extension(path) != "csv", cut);
            // One column is no table.
            if t.head.len() > 1 {
                Some(Got::Table(t, cut))
            } else {
                words()
            }
        }
        Kind::Markdown => {
            let b = look::head(path, TEXT).ok()?;
            Some(rich(&decode(&b), tones, f.size > b.len() as u64))
        }
        Kind::Web if source || !browser => words(),
        Kind::Mail if source => words(),
        Kind::Mail => match look::head(path, LETTER).ok().and_then(|b| mail::read(&b)) {
            Some(m) if browser => Some(Got::Mail(Box::new(m))),
            Some(m) => Some(rich(&m.markdown(&sent(&m), bytes), tones, false)),
            None => words(),
        },
        Kind::Web => Some(Got::Web(rules::url(path))),
        Kind::Installer => msi::read(path, PACKED).map(|p| rich(&p.markdown(bytes), tones, false)).or_else(guest),
        Kind::Text => words(),
        Kind::Other => guest().or_else(|| is_text(&head).then(words)?),
    }
}

/// When a letter was sent, by the clock here.
fn sent(m: &Mail) -> String {
    let Some(t) = m.sent.map(util::to_local) else { return String::new() };
    let (d, s) = (Date::from_days(t.div_euclid(86400)), t.rem_euclid(86400));
    format!("{} {}, {}:{:02}", long_date(d), d.y, s / 3600, s / 60 % 60)
}
fn rich(text: &str, tones: &Tones, cut: bool) -> Got {
    let pal = &tones.pal;
    let on = |c: Color| tones.sheet.mix(c.alpha(1.0), c.a);
    let c = markdown::Colors { text: on(pal.text), dim: on(pal.dim), accent: pal.accent, well: on(pal.track), line: on(pal.track) };
    Got::Rich(markdown::rtf(text, &c), cut)
}
fn texture(path: &str) -> Option<Got> {
    let t = dds::read(&look::head(path, 1 << 30).ok()?, TEXELS)?;
    let mut more = vec![t.format];
    if t.cube {
        more.push(tr("cube map").into());
    }
    if t.layers > 1 {
        more.push(plural(t.layers as u64, "layer", "layers"));
    }
    if t.mips > 1 {
        more.push(format!("{} mipmap", t.mips));
    }
    Some(Got::Picture(Pixels { w: t.w, h: t.h, bgra: t.bgra }, t.full, more.join(DOT)))
}

/// Where the pages come from.
#[derive(Clone)]
enum Source {
    Pdf(Arc<Pdf>),
    Comic(Arc<Comic>),
}

/// What the window has inside.
enum View {
    Wait,
    Picture {
        b: Rc<Bitmap>,
        /// At most as large as this where it fits as a whole.
        size: (f32, f32),
        /// How wide it really is.
        real: f32,
        zoom: Zoom,
        clear: bool,
    },
    Pages {
        from: Source,
        /// Their sizes, of which only the shape matters. In a comic they are like the first one until they are seen.
        sizes: Vec<(f32, f32)>,
        ready: HashMap<usize, Rc<Bitmap>>,
        asked: HashSet<usize>,
        wide: u32,
        /// The one that is shown, and how far it is scrolled if it is larger than the stage.
        page: usize,
        at: (f32, f32),
        rail: Rail,
    },
    /// Of a folder, whose files can be looked into in turn, or of an archive.
    List {
        items: Vec<Item>,
        all: usize,
        at: f32,
        folder: bool,
        chosen: Option<usize>,
    },
    /// The widths of its columns, how far it is scrolled, and the column it is sorted by.
    Table {
        t: Table,
        wide: Vec<f32>,
        at: (f32, f32),
        by: Option<(usize, bool)>,
    },
    Deck(Box<Show>),
    Media(Media),
    Text(HWND),
    Guest(Option<Guest>, HWND),
    /// A web page, and whether there is something to see yet.
    Web(Option<Page>, HWND, bool),
    Card(Option<Rc<Bitmap>>, &'static str),
}
/// The strip with all pages, small.
#[derive(Default)]
struct Rail {
    /// How far it is scrolled.
    at: f32,
    ready: HashMap<usize, Rc<Bitmap>>,
    asked: HashSet<usize>,
    /// The first one in view, for the thread that draws them: others may have scrolled away.
    eye: Arc<AtomicUsize>,
}
impl Rail {
    /// How high the place for a page is, by the shape of the first one.
    fn leaf(sizes: &[(f32, f32)]) -> f32 {
        sizes.first().map_or(LEAF, |s| LEAF * s.1 / s.0).clamp(LEAF * 0.5, LEAF * 1.6).round()
    }
    /// From one to the next, with its number below it.
    fn tall(sizes: &[(f32, f32)]) -> f32 {
        Rail::leaf(sizes) + 20.0 + 6.0
    }
    fn settle(&mut self, sizes: &[(f32, f32)], h: f32) {
        self.at = self.at.min(sizes.len() as f32 * Rail::tall(sizes) + GAP - h).max(0.0);
    }
}
struct Show {
    deck: Arc<Deck>,
    file: Arc<Vec<u8>>,
    at: usize,
    /// How far the strip is scrolled.
    strip: f32,
    small: HashMap<usize, Rc<Bitmap>>,
    /// The one shown and those next to it, at this width.
    large: HashMap<usize, Rc<Bitmap>>,
    wide: u32,
    asked: HashSet<usize>,
}
struct Media {
    player: MediaPlayer,
    /// The picture of a film.
    film: Option<(SpriteVisual, MediaPlayerSurface)>,
    art: Option<Rc<Bitmap>>,
}
impl Media {
    fn playing(&self) -> bool {
        self.player.PlaybackSession().and_then(|s| s.PlaybackState()).is_ok_and(|s| s == MediaPlaybackState::Playing)
    }
    /// Where it is and how long it is, in seconds.
    fn time(&self) -> (f64, f64) {
        let s = |t: Result<TimeSpan>| t.map_or(0.0, |t| t.Duration as f64 / 1e7);
        self.player.PlaybackSession().map_or((0.0, 0.0), |p| (s(p.Position()), s(p.NaturalDuration())))
    }
}
impl Show {
    /// From one small slide to the next.
    fn tall(&self) -> f32 {
        SMALL * self.deck.size.1 / self.deck.size.0 + GAP
    }
    /// The strip does not go beyond its ends.
    fn settle(&mut self, h: f32) {
        self.strip = self.strip.min(self.deck.slides.len() as f32 * self.tall() + GAP - h).max(0.0);
    }
}
impl Drop for Media {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        // Closing waits for the threads that draw the film, and now and then those wait for this one.
        let (player, surface) = (self.player.clone(), self.film.take().map(|f| f.1));
        look::thread("media-end", move || {
            let _ = player.Close();
            drop(surface);
        });
    }
}
impl Drop for View {
    fn drop(&mut self) {
        if let View::Guest(g, _) = self {
            // It has to go before its window does.
            g.take();
        }
        if let View::Web(p, ..) = self {
            p.take();
        }
        if let View::Text(h) | View::Guest(_, h) | View::Web(_, h, _) = self {
            unsafe {
                let _ = DestroyWindow(*h);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    // At the top.
    Open,
    /// A web page as it is written, or as it looks.
    Source,
    With,
    Reveal,
    Close,
    // At the bottom.
    Before,
    After,
    /// Back to the usual size, or from what fits to the real one.
    Zoom,
    // On the stage.
    PageBefore,
    PageAfter,
    Play,
    Seek,
    Sound,
    Volume,
    Full,
    Body,
}

const LATE: usize = 1;
const SECOND: usize = 2;
const DOT: &str = "  ·  ";

/// The colours. The greys are those of Arke, the accent is that of Smooth.
#[derive(Clone, Copy)]
struct Tones {
    /// `solid` is the ground of the two strips and of lists.
    pal: Palette,
    /// Behind pictures and pages.
    stage: Color,
    /// Behind text and code.
    paper: Color,
    /// The sheet with something to read, on the stage.
    sheet: Color,
}
impl Tones {
    fn new(pal: Palette) -> Tones {
        let (ink, stage, paper, over) = if pal.dark { (rgb(0xcdd0d5), rgb(0x101012), rgb(0x18191b), rgb(0x222326)) } else { (rgb(0x1b1b1b), rgb(0xf3f3f3), rgb(0xfbfbfb), Color::WHITE) };
        let pal = Palette {
            text: ink,
            dim: ink.alpha(if pal.dark { 0.7 } else { 0.72 }),
            faint: ink.alpha(if pal.dark { 0.6 } else { 0.65 }),
            card: ink.alpha(0.045),
            track: ink.alpha(0.08),
            line: ink.alpha(if pal.dark { 0.08 } else { 0.1 }),
            solid: over,
            ..pal
        };
        Tones { pal, stage, paper, sheet: stage.mix(Color::WHITE, if pal.dark { 0.045 } else { 0.8 }) }
    }
}

struct Viewer {
    window: isize,
    owner: Arc<AtomicIsize>,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    back: CompositionColorBrush,
    ground: SpriteVisual,
    head: Layer,
    body: Layer,
    /// What floats on the stage.
    over: Layer,
    foot: Layer,
    tones: Tones,
    pal: Palette,
    scale: f32,
    path: String,
    facts: Option<Facts>,
    icon: Option<Rc<Bitmap>>,
    /// More to say about it, next to its size.
    more: String,
    view: View,
    turn: u64,
    /// The same, for the threads that read: late ones need not begin.
    now: Arc<AtomicU64>,
    /// What is selected in the window this belongs to, as far as is known.
    told: Arc<Mutex<Option<String>>>,
    /// How many files further the arrow keys want to go, and whether that is being found out.
    steps: i32,
    stepping: bool,
    asked: Option<Instant>,
    /// The question that was answered last.
    seen: u64,
    /// Web pages as they are written; and whether there is a browser for them at all.
    source: bool,
    browser: bool,
    /// Since when another program shows its preview in here, and whether the user has come here on purpose.
    guest: Option<Instant>,
    mine: bool,
    wire: Wire,
    rx: Receiver<News>,
    out: bool,
    /// How loud it is.
    habits: Habits,
    /// The user is dragging an edge.
    own: bool,
    /// The sides that were dragged. They stay like that until the window is closed.
    dragged: (Option<f32>, Option<f32>),
    /// The stage that what is shown asks for, and where the middle of the window belongs.
    stage: (f32, f32),
    middle: Option<(i32, i32)>,
    /// How many letters the longest line of a text without a design has.
    letters: usize,
    place: Option<Place>,
    /// How large text and pages are.
    large: f32,
    /// Where the window was before it filled the screen.
    full: Option<RECT>,
    hover: Option<Spot>,
    grab: Option<(Spot, i32, i32)>,
    /// Where the button went down, until the pointer has moved.
    still: Option<(i32, i32)>,
    pointer: (i32, i32),
    moved: Instant,
    /// The click before on a film.
    clicked: Option<Instant>,
    files: Option<FileManager>,
    /// Parts of a step of the wheel, for what moves in whole steps.
    turned: f32,
}

impl Viewer {
    fn new(owner: isize) -> Result<Viewer> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
            let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            // Born on the screen it will be seen on, so that it knows its scale.
            let at = place_of(owner);
            let h = CreateWindowExW(ex, CLASS, w!("Smooth"), WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN, at.x + at.w / 2, at.y + at.h / 2, 10, 10, None, None, Some(hi.into()), None)?;
            let cfg = Config::load(&util::data_dir().join("config.toml"));
            let tones = Tones::new(look_of(&cfg));
            let pal = tones.pal;
            let (dark, round) = (BOOL(pal.dark as i32), DWMWCP_ROUND);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let gfx = Gfx::new()?;
            gfx.shared.set_family(&cfg.look.font);
            let c = &gfx.compositor;
            // Below the windows inside this one, which are those with text and those of other programs.
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let ground = c.CreateSpriteVisual()?;
            let back = c.CreateColorBrushWithColor(shade(pal.solid))?;
            ground.SetBrush(&back)?;
            let (head, body, over, foot) = (gfx.layer()?, gfx.layer()?, gfx.layer()?, gfx.layer()?);
            let all = root.Children()?;
            all.InsertAtTop(&ground)?;
            for l in [&body, &over, &foot, &head] {
                all.InsertAtTop(&l.visual)?;
            }
            let (tx, rx) = channel();
            let v = Viewer {
                window: id(h),
                owner: Arc::new(owner.into()),
                _target: target,
                root,
                back,
                ground,
                head,
                body,
                over,
                foot,
                gfx,
                tones,
                pal,
                scale: at.scale,
                path: String::new(),
                facts: None,
                icon: None,
                more: String::new(),
                view: View::Wait,
                turn: 0,
                now: Arc::default(),
                told: Arc::default(),
                steps: 0,
                stepping: false,
                asked: None,
                seen: 0,
                source: false,
                browser: true,
                guest: None,
                mine: false,
                wire: Wire { tx, window: id(h) },
                rx,
                out: false,
                habits: std::fs::read(habits()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
                own: false,
                dragged: (None, None),
                stage: (640.0, 400.0),
                middle: None,
                letters: 0,
                place: None,
                large: 1.0,
                full: None,
                hover: None,
                grab: None,
                still: None,
                pointer: (-1, -1),
                moved: Instant::now(),
                clicked: None,
                turned: 0.0,
                files: cfg.bar.files.clone(),
            };
            SCALE.set(v.scale);
            Ok(v)
        }
    }
    /// What is selected in the window this belongs to.
    fn tell(&self, path: Option<&str>) {
        *self.told.lock().unwrap() = path.map(String::from);
    }
    fn chosen(&self) -> bool {
        self.told.lock().unwrap().as_ref().is_some_and(|t| same(t, &self.path))
    }
    /// Look at the window this belongs to, ten times a second while there is something to see.
    fn follow(&self) {
        let (owner, wire, told) = (self.owner.clone(), self.wire.clone(), self.told.clone());
        look::thread("follow", move || {
            let (mut front, mut nobody) = (look::front(), 0);
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let (o, f) = (owner.load(Relaxed), look::front());
                // Nobody has the keyboard: it went down with the preview of another program that had taken it.
                nobody = if f == 0 { nobody + 1 } else { 0 };
                if nobody == 2 && (front == o || front == wire.window) && !wire.send(News::Front(0)) {
                    return;
                }
                if f != front && f != 0 {
                    front = f;
                    if !wire.send(News::Front(f)) {
                        return;
                    }
                }
                if f == o && look::is_explorer(o) && look::in_files() {
                    let Some(now) = look::selected(o) else { continue };
                    let mut t = told.lock().unwrap();
                    // If it is not known yet, the first look only finds out where things stand.
                    let new = t.as_ref().is_some_and(|t| !same(t, &now));
                    if new || t.is_none() {
                        *t = Some(now.clone());
                    }
                    drop(t);
                    if new && !wire.send(News::Selected(now)) {
                        return;
                    }
                }
            }
        });
    }

    // What to show.

    fn show(&mut self, path: String) {
        self.turn += 1;
        self.now.store(self.turn, Relaxed);
        SHOWN.set(path.clone());
        self.path = path.clone();
        // One after the other: only the last one is worth reading, above all from a slow drive.
        let rest = self.asked.replace(Instant::now()).is_some_and(|t| t.elapsed() < REST * 3);
        let (late, source, browser) = (self.now.clone(), self.source, self.browser);
        let (turn, wire, tones) = (self.turn, self.wire.clone(), self.tones);
        let (there, file, owner) = (wire.clone(), path.clone(), self.owner.load(Relaxed));
        look::thread("place", move || {
            there.send(News::Place(turn, look::place(owner, &file)));
        });
        look::thread("load", move || {
            if rest {
                std::thread::sleep(REST);
            }
            if late.load(Relaxed) == turn {
                wire.send(News::Got(turn, Box::new(load(&path, &tones, source, browser))));
            }
        });
        unsafe { SetTimer(Some(hwnd(self.window)), LATE, 250, None) };
    }
    fn news(&mut self, n: News) {
        match n {
            News::Got(t, a) if t == self.turn => self.got(*a),
            News::Page(t, i, p) if t == self.turn => {
                let View::Pages { ready, asked, sizes, from, page, .. } = &mut self.view else { return };
                match p {
                    Some(p) => {
                        asked.remove(&i);
                        if let (Source::Comic(_), Some(s)) = (&*from, sizes.get_mut(i)) {
                            *s = (p.w as f32, p.h as f32);
                        }
                        ready.insert(i, bitmap(p));
                    }
                    // It was not worth the while any more, but may be later.
                    None if i.abs_diff(*page) > 1 => {
                        asked.remove(&i);
                    }
                    None => {}
                }
                self.paint_body();
            }
            News::Leaf(t, i, p) if t == self.turn => {
                let View::Pages { rail, .. } = &mut self.view else { return };
                match p {
                    Some(p) => {
                        rail.ready.insert(i, bitmap(p));
                        rail.asked.remove(&i);
                    }
                    // It has scrolled away. If it is back by now, it is asked for again.
                    None => {
                        rail.asked.remove(&i);
                        if i.abs_diff(rail.eye.load(Relaxed)) > AROUND {
                            return;
                        }
                    }
                }
                self.paint_body();
            }
            News::Slide(t, i, p) if t == self.turn => self.slide(i, p),
            News::Opened(t) if t == self.turn => {
                let size = match &self.view {
                    View::Media(m) if m.film.is_some() => m.player.PlaybackSession().and_then(|s| Ok((s.NaturalVideoWidth()?, s.NaturalVideoHeight()?))).ok(),
                    _ => None,
                };
                if let Some((w, h)) = size.filter(|s| s.0 > 0 && s.1 > 0) {
                    self.more = format!("{w} × {h}");
                    self.fit();
                }
                self.paint();
            }
            // Windows has nothing that plays this.
            News::Failed(t) if t == self.turn => {
                let art = match &self.view {
                    View::Media(m) => m.art.clone(),
                    _ => return,
                };
                self.set(View::Card(art, tr("Windows cannot play this format")));
                self.fit();
                self.tell_keys();
                self.paint();
            }
            News::Stepped(p) => {
                self.stepping = false;
                if let Some(p) = p {
                    if !same(&p, &self.path) {
                        self.show(p);
                    }
                    if self.steps != 0 {
                        self.go_on();
                    }
                } else {
                    // That was the last one.
                    self.steps = 0;
                }
            }
            News::Web(t, true) if t == self.turn => {
                if let View::Web(_, h, seen) = &mut self.view {
                    *seen = true;
                    let _ = unsafe { ShowWindow(*h, SW_SHOWNOACTIVATE) };
                }
            }
            // Then as it is written.
            News::Web(t, false) if t == self.turn => {
                self.browser = false;
                self.show(self.path.clone());
            }
            News::Place(t, p) if t == self.turn => {
                self.place = p;
                self.tell_keys();
                self.paint_foot();
            }
            News::Front(0) => {
                util::earn_foreground();
                let _ = unsafe { SetForegroundWindow(hwnd(if self.mine { self.window } else { self.owner.load(Relaxed) })) };
            }
            News::Front(f) => {
                self.layer(f);
                // The preview of another program has taken the keyboard, which nobody has asked for.
                if f == self.window && !self.mine && self.guest.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                    let _ = unsafe { SetForegroundWindow(hwnd(self.owner.load(Relaxed))) };
                }
                if f != self.window {
                    self.mine = false;
                }
            }
            News::Selected(p) if !same(&p, &self.path) => self.show(p),
            _ => {}
        }
    }
    /// Above the window it belongs to, but not above whatever else is in front.
    fn layer(&self, front: isize) {
        if self.full.is_some() {
            return;
        }
        let mine = front == self.owner.load(Relaxed) || front == self.window;
        let after = if mine { HWND_TOPMOST } else { hwnd(front) };
        unsafe {
            let _ = SetWindowPos(hwnd(self.window), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    fn set(&mut self, v: View) {
        unsafe {
            let _ = KillTimer(Some(hwnd(self.window)), SECOND);
        }
        if let View::Media(m) = &self.view {
            if let Some((film, _)) = &m.film {
                let _ = self.root.Children().and_then(|c| c.Remove(film));
            }
        }
        self.view = v;
        if !matches!(self.view, View::Media(_) | View::Wait) {
            self.fill_screen(false);
        }
    }
    fn got(&mut self, a: Answer) {
        self.seen = self.turn;
        self.facts = a.facts;
        self.icon = a.icon.map(bitmap);
        self.more.clear();
        self.turned = 0.0;
        self.guest = None;
        self.mine = look::front() == self.window;
        // What was there goes first: a film goes on talking, and a window would stay on top.
        self.set(View::Wait);
        match a.got {
            Got::Picture(p, (w, h), more) => {
                self.more = format!("{w} × {h}");
                if !more.is_empty() {
                    self.more += &format!("{DOT}{more}");
                }
                let clear = p.bgra.as_chunks::<4>().0.iter().any(|q| q[3] < 255);
                let size = (w as f32 / self.scale, h as f32 / self.scale);
                self.view = View::Picture { b: bitmap(p), size, real: size.0, zoom: Zoom::default(), clear };
            }
            Got::Drawing(b, size) => {
                // Large enough to fill the window, and to be looked at more closely.
                let k = (2400.0 / size.0.max(size.1)).clamp(0.1, 64.0);
                self.view = match self.gfx.svg(&b, size, k) {
                    Ok((w, h, px)) => View::Picture { b: Bitmap::new(w, h, px), size: (1e4, 1e4 * size.1 / size.0), real: size.0, zoom: Zoom::default(), clear: true },
                    Err(_) => View::Card(None, ""),
                };
            }
            Got::Pages(pdf) => {
                self.more = plural(pdf.pages as u64, "page", "pages");
                let sizes = pdf.sizes.clone();
                self.view = View::Pages { from: Source::Pdf(Arc::new(pdf)), sizes, ready: HashMap::new(), asked: HashSet::new(), wide: 0, page: 0, at: (0.0, 0.0), rail: Rail::default() };
            }
            Got::Comic(c, first) => {
                self.more = plural(c.len() as u64, "page", "pages");
                let sizes = vec![(first.w as f32, first.h as f32); c.len()];
                self.view =
                    View::Pages { from: Source::Comic(Arc::new(c)), sizes, ready: HashMap::from([(0, bitmap(first))]), asked: HashSet::new(), wide: 0, page: 0, at: (0.0, 0.0), rail: Rail::default() };
            }
            Got::List(items, all) => {
                self.more = plural(all as u64, "item", "items");
                let folder = self.facts.as_ref().is_some_and(|f| f.folder);
                self.view = View::List { items, all, at: 0.0, folder, chosen: None };
            }
            Got::Text(t, cut) => {
                if cut {
                    self.more = tr("only the beginning").into();
                }
                let prose = prose(&self.path);
                // A tab is worth about as much as these, and nobody has to read a longer line at once.
                self.letters = t.lines().map(|l| l.chars().take(400).map(|c| if c == '\t' { 6 } else { 1 }).sum()).max().unwrap_or(0);
                self.view = self.text_box(&t, prose, false).map_or(View::Card(None, ""), View::Text);
            }
            Got::Rich(t, cut) => {
                if cut {
                    self.more = tr("only the beginning").into();
                }
                self.view = self.text_box(&t, true, true).map_or(View::Card(None, ""), View::Text);
            }
            Got::Table(t, cut) => {
                self.more = plural(t.rows.len() as u64, "row", "rows") + ", " + &plural(t.head.len() as u64, "column", "columns");
                if cut {
                    self.more += &format!(" ({})", tr("only the beginning"));
                }
                let wide: Vec<f32> = (0..t.head.len()).map(|i| self.column(&t, i)).collect();
                self.view = View::Table { t, wide, at: (0.0, 0.0), by: None };
            }
            Got::Deck(deck, file) => {
                self.more = plural(deck.all as u64, "slide", "slides");
                let show = Show { deck: Arc::new(deck), file: Arc::new(file), at: 0, strip: 0.0, small: HashMap::new(), large: HashMap::new(), wide: 0, asked: HashSet::new() };
                self.view = View::Deck(Box::new(show));
            }
            Got::Media(f, film, art) => match self.play(&f, film) {
                Ok((player, film)) => {
                    self.moved = Instant::now();
                    self.view = View::Media(Media { player, film, art: art.map(bitmap) });
                    unsafe { SetTimer(Some(hwnd(self.window)), SECOND, 250, None) };
                }
                Err(_) => self.view = View::Card(art.map(bitmap), tr("Windows cannot play this format")),
            },
            Got::Guest(who) => {
                // The window comes first; the preview may take a while.
                self.size_for(self.usual());
                self.paint();
                self.appear();
                self.guest = Some(Instant::now());
                self.view = self.guest(&who);
            }
            Got::Web(url) => {
                self.size_for(self.usual());
                self.view = self.web(What::File(url));
            }
            Got::Mail(m) => {
                self.size_for(self.usual());
                self.view = self.web(self.letter(*m));
            }
            Got::Card(p, why) => self.view = View::Card(p.map(bitmap), why),
        }
        // Only a film is worth the whole screen.
        if !matches!(&self.view, View::Media(m) if m.film.is_some()) {
            self.fill_screen(false);
        }
        self.fit();
        self.paint();
        self.appear();
        self.tell_keys();
        // Unless the user was here before, the keyboard goes back to where the files are.
        if self.guest.is_some() && !self.mine && look::front() == self.window {
            let _ = unsafe { SetForegroundWindow(hwnd(self.owner.load(Relaxed))) };
        }
        // If the keyboard is here, it stays here with the next file.
        if look::front() == self.window {
            self.hold();
        }
    }
    /// Give the keyboard to what can use it.
    fn hold(&mut self) {
        let me = hwnd(self.window);
        let to = match &mut self.view {
            View::Text(h) => *h,
            View::List { items, folder: true, chosen, .. } => {
                *chosen = chosen.or((!items.is_empty()).then_some(0));
                me
            }
            _ => me,
        };
        let _ = unsafe { SetFocus(Some(to)) };
        self.paint_body();
    }
    fn take_keys(&mut self) {
        self.mine = true;
        util::earn_foreground();
        let _ = unsafe { SetForegroundWindow(hwnd(self.window)) };
        self.hold();
    }
    /// How wide a column has to be: for its longest cells, but not for a whole story.
    fn column(&self, t: &Table, i: usize) -> f32 {
        let sh = &self.gfx.shared;
        let mut long: Vec<&str> = t.rows.iter().take(2000).map(|r| r[i].as_str()).collect();
        long.sort_by_key(|c| std::cmp::Reverse(c.chars().count()));
        let cells = long.iter().take(4).map(|c| sh.measure(&c.chars().take(80).collect::<String>(), 13.0, 400, None).0).fold(0.0, f32::max);
        // The sign for the order has room next to the name.
        let head = sh.measure(&t.head[i], 12.5, 600, None).0 + 18.0;
        cells.max(head).clamp(36.0, 340.0) + 24.0
    }
    /// The keys that are of use for what is shown, also while the keyboard is elsewhere.
    fn tell_keys(&self) {
        // Left and right always: in a list whose files are below each other they would do nothing, or something else.
        let keys = rules::ASIDE
            | match &self.view {
                View::Pages { sizes, .. } => rules::ZOOMS | if sizes.len() > 1 { rules::PAGES } else { 0 },
                View::Deck(s) if s.deck.slides.len() > 1 => rules::PAGES,
                View::Media(_) => rules::PLAYER,
                View::Picture { .. } | View::Text(_) | View::Web(..) => rules::ZOOMS,
                View::Guest(..) => rules::GUEST,
                _ => 0,
            };
        look::want(self.window, keys);
    }
    /// A slide has its pictures; now it can be painted.
    fn slide(&mut self, i: usize, p: Vec<(String, Pixels)>) {
        let View::Deck(s) = &mut self.view else { return };
        s.asked.remove(&i);
        let Some(slide) = s.deck.slides.get(i) else { return };
        let pics: deck::Pictures = p.into_iter().map(|(n, p)| (n, bitmap(p))).collect();
        let (w, h) = s.deck.size;
        let make = |wide: u32| {
            let k = wide as f32 / w;
            let tall = (h * k).round().max(1.0) as u32;
            self.gfx.offscreen(wide, tall, k, |p| deck::draw(p, slide, &pics)).map(|b| Bitmap::new(wide, tall, b)).ok()
        };
        if let Some(b) = (!s.small.contains_key(&i)).then(|| make((SMALL * self.scale) as u32)).flatten() {
            s.small.insert(i, b);
        }
        if s.wide > 0 && i.abs_diff(s.at) <= 1 {
            if let Some(b) = make(s.wide) {
                s.large.insert(i, b);
            }
        }
        self.paint_body();
    }
    fn appear(&mut self) {
        let h = hwnd(self.window);
        unsafe {
            let _ = KillTimer(Some(h), LATE);
            let _ = SetWindowTextW(h, &HSTRING::from(file_name(&self.path)));
            if !self.out {
                self.resize();
                self.paint();
                self.out = true;
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn child(&self, class: PCWSTR, style: WINDOW_STYLE) -> Result<HWND> {
        unsafe { CreateWindowExW(Default::default(), class, w!(""), WS_CHILD | WS_VISIBLE | style, 0, 0, 10, 10, Some(hwnd(self.window)), None, Some(GetModuleHandleW(None)?.into()), None) }
    }
    /// Text goes into a box of Windows, where it can be selected, copied and read aloud.
    fn text_box(&self, t: &str, prose: bool, rich: bool) -> Result<HWND> {
        unsafe {
            LoadLibraryW(w!("Msftedit.dll"))?;
            let mut style = WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_READONLY) as u32);
            if !prose {
                style |= WS_HSCROLL | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
            }
            let h = self.child(w!("RICHEDIT50W"), style)?;
            let send = |m: u32, w: usize, l: isize| SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM(l)));
            let colour = |c: Color| COLORREF((c.b * 255.0) as u32 * 0x10000 + (c.g * 255.0) as u32 * 0x100 + (c.r * 255.0) as u32);
            if self.pal.dark {
                let _ = SetWindowTheme(h, w!("DarkMode_Explorer"), None);
            }
            send(EM_SETBKGNDCOLOR, 0, colour(if rich { self.tones.sheet } else { self.tones.paper }).0 as isize);
            send(EM_EXLIMITTEXT, 0, i32::MAX as isize);
            let mut f = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_COLOR | CFM_FACE | CFM_SIZE, yHeight: 210, crTextColor: colour(self.pal.text), ..Default::default() };
            for (to, c) in f.szFaceName.iter_mut().zip("Consolas".encode_utf16()) {
                *to = c;
            }
            if rich {
                // The box takes the text for what it is by its first letters, which are all of the oldest kind.
                let s: Vec<u8> = t.bytes().chain([0]).collect();
                let how = SETTEXTEX { flags: ST_DEFAULT, codepage: 1252 };
                send(EM_SETTEXTEX, &how as *const _ as usize, s.as_ptr() as isize);
                send(EM_SETSEL, 0, 0);
                zoom_text(h, self.large);
                return Ok(h);
            }
            // For what comes, and for all of it.
            send(EM_SETCHARFORMAT, 0, &f as *const _ as isize);
            SetWindowTextW(h, &HSTRING::from(t))?;
            send(EM_SETCHARFORMAT, 4, &f as *const _ as isize);
            zoom_text(h, self.large);
            Ok(h)
        }
    }
    fn guest(&self, who: &GUID) -> View {
        let Ok(h) = self.child(w!("STATIC"), WS_CLIPCHILDREN) else { return View::Card(None, "") };
        let a = self.inside();
        self.put(h, a);
        match Guest::show(who, &self.path, id(h), self.px(a.w), self.px(a.h)) {
            Ok(g) => View::Guest(Some(g), h),
            Err(_) => {
                unsafe {
                    let _ = DestroyWindow(h);
                }
                View::Card(apps::preview(&self.path, 512).map(bitmap), "")
            }
        }
    }
    fn letter(&self, m: Mail) -> What {
        let t = &self.tones;
        let css = |c: Color| {
            let c = t.paper.mix(c.alpha(1.0), c.a);
            let n = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            format!("#{:02x}{:02x}{:02x}", n(c.r), n(c.g), n(c.b))
        };
        let style = mail::Style { paper: css(t.paper), text: css(t.pal.text), dim: css(t.pal.dim), line: css(t.pal.track), dark: t.pal.dark };
        let when = sent(&m);
        What::Made { home: mail::HOME, rules: mail::RULES, answer: Box::new(move |url| m.answer(url, &style, &when, bytes)) }
    }
    fn web(&self, what: What) -> View {
        let Ok(h) = self.child(w!("STATIC"), WS_CLIPCHILDREN) else { return View::Card(None, "") };
        // Until there is something in it.
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
        self.put(h, self.inside());
        let (turn, wire) = (self.turn, self.wire.clone());
        let page = Page::show(what, id(h), self.window, self.large as f64, move |ok| {
            wire.send(News::Web(turn, ok));
        });
        View::Web(Some(page), h, false)
    }
    fn play(&self, f: &MediaSource, film: bool) -> Result<(MediaPlayer, Option<(SpriteVisual, MediaPlayerSurface)>)> {
        let p = MediaPlayer::new()?;
        // Nothing for the media keys and for the pill: it is only a look.
        p.CommandManager()?.SetIsEnabled(false)?;
        p.SetVolume(self.habits.volume)?;
        p.SetIsMuted(self.habits.muted)?;
        let (turn, a, b) = (self.turn, self.wire.clone(), self.wire.clone());
        p.MediaOpened(&TypedEventHandler::new(move |_, _| {
            a.send(News::Opened(turn));
            Ok(())
        }))?;
        p.MediaFailed(&TypedEventHandler::new(move |_, _| {
            b.send(News::Failed(turn));
            Ok(())
        }))?;
        let film = if film {
            let c = &self.gfx.compositor;
            let surface = p.GetSurface(c)?;
            let brush = c.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
            brush.SetStretch(CompositionStretch::Uniform)?;
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&brush)?;
            self.root.Children()?.InsertAbove(&v, &self.body.visual)?;
            Some((v, surface))
        } else {
            None
        };
        p.SetSource(f)?;
        p.Play()?;
        Ok((p, film))
    }

    // Where things are, in units of the interface.

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }
    fn size(&self) -> (f32, f32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd(self.window), &mut r) };
        (r.right as f32 / self.scale, r.bottom as f32 / self.scale)
    }
    /// The stage, between the two strips.
    fn area(&self) -> Rect {
        let (w, h) = self.size();
        if self.full.is_some() {
            return rect(0.0, 0.0, w, h);
        }
        rect(0.0, HEAD, w, (h - HEAD - FOOT).max(1.0))
    }
    /// Whether it is something to read, on a sheet.
    fn reads(&self) -> bool {
        matches!(self.view, View::Text(_)) && matches!(kind(&self.path, false, &[]), Kind::Markdown | Kind::Installer)
            || matches!(self.view, View::Text(_)) && !self.browser && kind(&self.path, false, &[]) == Kind::Mail
    }
    /// That sheet, on the stage.
    fn sheet(&self) -> Option<Rect> {
        let a = self.area();
        self.reads().then(|| rect(0.0, a.y, a.w, a.h).center((READ * self.large + 64.0).min(a.w - 2.0 * PAD), a.h - 2.0 * PAD))
    }
    /// Room for a window in this one, which leaves the edges free to be dragged.
    fn inside(&self) -> Rect {
        if let Some(s) = self.sheet() {
            return rect(s.x + 32.0, s.y + 20.0, (s.w - 38.0).max(1.0), (s.h - 32.0).max(1.0));
        }
        let a = self.area();
        if matches!(self.view, View::Web(..)) || matches!(self.view, View::Wait) && matches!(kind(&self.path, false, &[]), Kind::Web | Kind::Mail) {
            return rect(EDGE, a.y, (a.w - 2.0 * EDGE).max(1.0), a.h);
        }
        rect(GAP, a.y + 6.0, (a.w - GAP - EDGE).max(1.0), (a.h - 6.0).max(1.0))
    }
    fn put(&self, h: HWND, a: Rect) {
        unsafe {
            let _ = SetWindowPos(h, None, self.px(a.x), self.px(a.y), self.px(a.w), self.px(a.h), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    /// The screen the window is on, or will be on.
    fn screen(&self) -> util::Monitor {
        if self.out {
            screen(id(HWND(unsafe { MonitorFromWindow(hwnd(self.window), MONITOR_DEFAULTTONEAREST) }.0)))
        } else {
            place_of(self.owner.load(Relaxed))
        }
    }
    /// The largest stage there is room for.
    fn most(&self) -> (f32, f32) {
        let at = self.screen();
        let (w, h) = rules::room((at.w as f32 / self.scale, at.h as f32 / self.scale));
        (w, (h - HEAD - FOOT).max(1.0))
    }
    /// How large a page may be shown before it is only blown up. If the user wants a larger window, it is for a larger page.
    fn paper(&self) -> f32 {
        match &self.view {
            View::Pages { from: Source::Pdf(_), .. } if self.dragged == (None, None) => PAPER,
            _ => f32::INFINITY,
        }
    }
    /// The stage for what does not say how large it is.
    fn usual(&self) -> (f32, f32) {
        match extension(&self.path).as_str() {
            // Pages that stand upright, one below the other.
            "eml" | "doc" | "docx" | "docm" | "dot" | "dotx" | "rtf" | "odt" => (920.0, ROOM.1),
            _ => ROOM,
        }
    }
    /// The stage that what is shown asks for. `None`: it is not known yet, so the window stays as it is.
    fn wish(&self) -> Option<(f32, f32)> {
        let most = self.most();
        let read = (most.0.min(ROOM.0), most.1.min(ROOM.1));
        let longest = |v: &mut Vec<&str>| {
            v.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));
            v.iter().take(4).map(|s| self.wide(s, 13.0, 400)).fold(0.0, f32::max)
        };
        Some(match &self.view {
            View::Wait => return None,
            View::Picture { b, size, real, .. } => {
                let shape = b.h as f32 / b.w.max(1) as f32;
                // A drawing is as sharp at any size, and often made to be tiny.
                let w = if size.0 >= 1e4 { real.max(640.0 / shape.max(1.0)) } else { size.0 };
                rules::shrink((w, w * shape), most)
            }
            View::Pages { sizes, page, .. } => {
                let (w, h) = sizes.get(*page).copied().unwrap_or((1.0, 1.0));
                let (left, low) = if sizes.len() > 1 { (RAIL, LOW) } else { (0.0, PAD) };
                let (more, high) = (left + 2.0 * PAD, most.1.min(TALL));
                let k = ((most.0 - more) / w).min((high - PAD - low) / h).min(self.paper()) * self.large;
                ((w * k + more).min(most.0), (h * k + PAD + low).min(high))
            }
            View::List { items, all, .. } => {
                let w = longest(&mut items.iter().map(|i| i.name.as_str()).collect()) + 170.0;
                let more = if *all > items.len() { ROW } else { 0.0 };
                (w.clamp(520.0, 900.0), (items.len().max(4) as f32 * ROW + 2.0 * GAP + more).min(read.1))
            }
            View::Table { t, wide, .. } => (wide.iter().sum::<f32>() + 2.0 * GAP, ((t.rows.len() + 1) as f32 * ROW + 2.0 * GAP).min(read.1)),
            View::Deck(s) => {
                let left = strip(&s.deck);
                let low = if left > 0.0 { LOW } else { PAD };
                let (w, h) = s.deck.size;
                let k = ((read.0 - left - 2.0 * PAD) / w).min((read.1 - PAD - low) / h).max(0.01);
                (w * k + left + 2.0 * PAD, h * k + PAD + low)
            }
            View::Media(m) if m.film.is_some() => {
                let size = m.player.PlaybackSession().and_then(|s| Ok((s.NaturalVideoWidth()? as f32, s.NaturalVideoHeight()? as f32))).unwrap_or_default();
                match size {
                    (w, h) if w > 0.0 && h > 0.0 => {
                        // The controls need some room, and a small film is no worse for being larger.
                        let k = (560.0 * self.scale / w).max(1.0) / self.scale;
                        rules::shrink((w * k, h * k), most)
                    }
                    _ if self.out => return None,
                    _ => rules::shrink((960.0, 540.0), most),
                }
            }
            View::Media(_) => (460.0, 260.0 + CONTROLS + PAD),
            View::Text(h) => self.written(*h, read),
            View::Guest(..) | View::Web(..) => self.usual(),
            View::Card(..) => {
                let e = self.empty();
                (500.0, e.3.bottom() - e.0.y + 2.0 * PAD)
            }
        })
    }
    /// The stage for a text: as wide as its lines, or as is good to read, and as high as it then is.
    fn written(&self, h: HWND, most: (f32, f32)) -> (f32, f32) {
        let sheet = self.reads();
        // What is around the box: that of `sheet` and `inside`.
        let (more, low) = if sheet { (38.0 + 2.0 * PAD, 32.0 + 2.0 * PAD) } else { (GAP + EDGE, 6.0) };
        let bar = 22.0;
        let lines = self.letters as f32 * LETTERS.0 * self.large + bar;
        let wide = match () {
            _ if sheet => READ * self.large + 64.0 - 38.0,
            _ if prose(&self.path) => lines.min(READ * self.large),
            _ => lines,
        };
        let w = (wide + more).clamp(520.0f32.min(most.0), most.0);
        unsafe {
            // As the box counts them, with one for the end of a line.
            let how = GETTEXTLENGTHEX { flags: GTL_DEFAULT, codepage: 1200 };
            let letters = SendMessageW(h, EM_GETTEXTLENGTHEX, Some(WPARAM(&how as *const _ as usize)), None).0;
            // Looking for the end of a long one takes time, and it fills the window anyway.
            if letters > 60_000 {
                return (w, most.1);
            }
            let _ = SetWindowPos(h, None, 0, 0, self.px(w - more), self.px(most.1), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            let mut end = POINT::default();
            SendMessageW(h, EM_POSFROMCHAR, Some(WPARAM(&mut end as *mut _ as usize)), Some(LPARAM(letters)));
            // The last line itself, and the bar below lines that are too long.
            let last = LETTERS.1 * self.large + if !sheet && !prose(&self.path) && lines > w - more { bar } else { 0.0 };
            (w, (end.y as f32 / self.scale + last + 14.0 + low).clamp(180.0, most.1))
        }
    }
    /// Ask for a stage, and make the window fit it if it is there already.
    fn size_for(&mut self, stage: (f32, f32)) {
        self.stage = stage;
        if self.out {
            self.resize();
        }
    }
    fn fit(&mut self) {
        if let Some(s) = self.wish() {
            self.size_for(s);
        }
    }
    /// Give the window its size, in the middle of the screen it belongs to, or around the place where it is.
    fn resize(&mut self) {
        if self.full.is_some() {
            return;
        }
        unsafe {
            let me = hwnd(self.window);
            let at = self.screen();
            let (cx, cy) = *self.middle.get_or_insert((at.x + at.w / 2, at.y + at.h / 2));
            let (w, h) = rules::card((at.w as f32 / self.scale, at.h as f32 / self.scale), (self.stage.0, self.stage.1 + HEAD + FOOT), self.dragged);
            let (w, h) = (self.px(w), self.px(h));
            let x = (cx - w / 2).clamp(at.x, (at.x + at.w - w).max(at.x));
            let y = (cy - h / 2).clamp(at.y, (at.y + at.h - h).max(at.y));
            let _ = SetWindowPos(me, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    /// The user has put it somewhere.
    fn moved_to(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd(self.window), &mut r) }.is_ok() {
            self.middle = Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2));
        }
    }
    /// A film over the whole screen, and back.
    fn fill_screen(&mut self, on: bool) {
        if on == self.full.is_some() {
            return;
        }
        let me = hwnd(self.window);
        unsafe {
            let to = if on {
                let mut r = RECT::default();
                let _ = GetWindowRect(me, &mut r);
                self.full = Some(r);
                let m = screen(id(HWND(MonitorFromWindow(me, MONITOR_DEFAULTTONEAREST).0)));
                RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h }
            } else {
                self.full.take().unwrap_or_default()
            };
            FULL.set(on);
            let round = if on { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
            let _ = DwmSetWindowAttribute(me, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let _ = SetWindowPos(me, Some(HWND_TOPMOST), to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOACTIVATE);
        }
        // How large the film is may have become known meanwhile.
        self.resize();
        self.paint();
    }
    /// How wide a line is, for buttons that fit their words.
    fn wide(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.gfx.shared.measure(s, size, weight, None).0.ceil()
    }
    /// Whether it can be shown in two ways.
    fn is_web(&self) -> bool {
        self.browser && self.facts.as_ref().is_some_and(|f| !f.folder && !f.online) && matches!(kind(&self.path, false, &[]), Kind::Web | Kind::Mail)
    }
    /// Everything that can be clicked, and where. What comes first is on top.
    fn spots(&self) -> Vec<(Spot, Rect)> {
        let (w, h) = self.size();
        let a = self.area();
        let mut v = vec![];
        if self.full.is_none() {
            let mut x = w - 8.0;
            let mut top = |s: Spot, wide: f32, tall: f32| {
                x -= wide;
                v.push((s, rect(x, (HEAD - tall) / 2.0, wide, tall)));
                // Closing is set apart by a line.
                x -= if s == Spot::Close { 13.0 } else { 4.0 };
            };
            top(Spot::Close, BUTTON, BUTTON);
            top(Spot::Reveal, BUTTON, BUTTON);
            if self.facts.as_ref().is_some_and(|f| !f.folder) {
                top(Spot::With, BUTTON, BUTTON);
            }
            if self.is_web() {
                top(Spot::Source, BUTTON, BUTTON);
            }
            top(Spot::Open, self.wide(tr("Open"), 13.0, 400) + 24.0, 28.0);
            let y = h - FOOT + (FOOT - BUTTON) / 2.0;
            let after = rect(w - 8.0 - BUTTON, y, BUTTON, BUTTON);
            let n = self.wide(&self.position(), 12.0, 400).max(56.0) + 8.0;
            let before = after.offset(-n - BUTTON, 0.0);
            v.push((Spot::After, after));
            v.push((Spot::Before, before));
            if let (View::Text(_) | View::Web(..), Some(s)) = (&self.view, self.zoomed()) {
                // The text is a window of its own, over all that is painted, so this cannot float there.
                let n = self.wide(&s, 12.0, 400) + 20.0;
                v.push((Spot::Zoom, rect(before.x - n - 8.0, y + 3.0, n, BUTTON - 6.0)));
            }
        }
        let low = a.bottom() - GAP - PILL;
        match &self.view {
            View::Media(m) => {
                let y = a.bottom() - 8.0 - BUTTON;
                let mut right = a.right() - 12.0;
                if m.film.is_some() {
                    right -= BUTTON;
                    v.push((Spot::Full, rect(right, y, BUTTON, BUTTON)));
                }
                right -= 76.0 + 8.0;
                v.push((Spot::Volume, rect(right, y, 76.0, BUTTON)));
                v.push((Spot::Sound, rect(right - BUTTON - 2.0, y, BUTTON, BUTTON)));
                v.push((Spot::Play, rect(12.0, y, BUTTON, BUTTON)));
                v.push((Spot::Seek, rect(16.0, y - 20.0, a.w - 32.0, 18.0)));
            }
            View::Picture { .. } | View::Pages { .. } | View::Deck(_) => {
                if let Some(s) = self.zoomed() {
                    let n = self.wide(&s, 12.0, 400) + 28.0;
                    v.push((Spot::Zoom, rect(a.right() - GAP - n, low, n, PILL)));
                }
                if let Some(s) = self.leaf() {
                    let n = self.wide(&s, 12.0, 400).max(88.0) + 8.0;
                    let left = match &self.view {
                        View::Pages { sizes, .. } => rail(sizes.len(), a),
                        View::Deck(s) => strip(&s.deck),
                        _ => 0.0,
                    };
                    let r = rect(a.x + left, low, a.w - left, PILL).center(n + 2.0 * BUTTON + 8.0, PILL);
                    v.push((Spot::PageBefore, rect(r.x + 2.0, r.y + 2.0, BUTTON, BUTTON)));
                    v.push((Spot::PageAfter, rect(r.right() - 2.0 - BUTTON, r.y + 2.0, BUTTON, BUTTON)));
                }
            }
            View::Card(..) => v.push((Spot::Open, self.empty().3)),
            _ => {}
        }
        v
    }
    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        self.spots().into_iter().find(|s| s.1.contains(x, y)).map(|s| s.0).or_else(|| self.area().contains(x, y).then_some(Spot::Body))
    }
    fn at(&self, s: Spot) -> Option<Rect> {
        self.spots().into_iter().find(|x| x.0 == s).map(|x| x.1)
    }
    /// Where the picture, the two lines and the button are if there is nothing to look into.
    fn empty(&self) -> (Rect, Rect, Rect, Rect) {
        let a = self.area();
        let big = if matches!(&self.view, View::Card(Some(b), _) if b.w > 256 || b.h > 256) { 200.0 } else { 96.0 };
        let all = big + 118.0;
        let y = a.y + ((a.h - all) / 2.0).max(0.0);
        let line = |y: f32, h: f32| rect(a.x + PAD, y, a.w - 2.0 * PAD, h);
        let open = self.wide(tr("Open"), 13.0, 600) + 36.0;
        (line(y, big), line(y + big + 16.0, 22.0), line(y + big + 40.0, 18.0), line(y + big + 78.0, 34.0).center(open, 34.0))
    }

    // What the buttons say.

    /// `14 of 16`.
    fn position(&self) -> String {
        self.place.map(|p| format!("{} {} {}", p.at + 1, tr("of"), p.of)).unwrap_or_default()
    }
    /// Which page or slide of how many, and how many can be shown.
    fn leaves(&self) -> Option<(usize, usize)> {
        match &self.view {
            View::Pages { sizes, page, .. } => Some((*page, sizes.len())),
            View::Deck(s) => Some((s.at, s.deck.slides.len())),
            _ => None,
        }
    }
    fn leaf(&self) -> Option<String> {
        let (i, _) = self.leaves().filter(|l| l.1 > 1)?;
        let (word, all) = match &self.view {
            View::Pages { from: Source::Pdf(pdf), .. } => (tr("Page"), pdf.pages),
            View::Pages { sizes, .. } => (tr("Page"), sizes.len()),
            View::Deck(s) => (tr("Slide"), s.deck.all),
            _ => return None,
        };
        Some(format!("{word} {} {} {all}", i + 1, tr("of")))
    }
    /// How large it is shown, where that can be changed. For text and pages only while it is not the usual size.
    fn zoomed(&self) -> Option<String> {
        match &self.view {
            View::Picture { b, size, real, zoom, .. } => {
                let part = shown(b, *size, self.area()).0 * zoom.by / real.max(0.01) * 100.0;
                let part = if part < 1.0 { "< 1%".into() } else { format!("{part:.0}%") };
                Some(if zoom.by > 1.0 || part == "100%" { part } else { format!("{}{DOT}{part}", tr("Fit")) })
            }
            View::Text(_) | View::Web(..) | View::Pages { .. } => (self.large != 1.0).then(|| format!("{:.0}%", self.large * 100.0)),
            _ => None,
        }
    }
    /// The keys and what they do, for the strip at the bottom.
    fn keys(&self) -> Vec<(&'static [&'static str], &'static str)> {
        let pages = self.leaves().is_some_and(|l| l.1 > 1);
        let film = matches!(&self.view, View::Media(m) if m.film.is_some());
        let media = matches!(self.view, View::Media(_));
        let turn = pages && !self.place.is_some_and(|p| p.aside);
        let mut v: Vec<(&'static [&'static str], &'static str)> = vec![];
        v.push(if matches!(self.view, View::List { folder: true, chosen: Some(_), .. }) {
            (&["←", "→"], tr("Previous / next"))
        } else if media || turn {
            (&["↑", "↓"], tr("Previous / next"))
        } else {
            (&["←", "→", "↑", "↓"], tr("Previous / next"))
        });
        if pages {
            v.push((if turn { &["←", "→", "PgUp", "PgDn"] } else { &["PgUp", "PgDn"] }, tr("Pages")));
        }
        if media {
            v.push((&["K"], tr("Play / pause")));
            v.push((&["←", "→"], tr("5 s back / on")));
        }
        if film {
            v.push((&["F"], tr("Full screen")));
        }
        v.push((&["Enter"], tr("Open")));
        v.push((&["Esc"], tr("Close")));
        v
    }

    // What happens.

    fn event(&mut self, e: Ev) {
        let s = self.scale;
        match e {
            Ev::Size => self.paint(),
            Ev::Own => self.own = true,
            Ev::Sized => {
                if std::mem::take(&mut self.own) {
                    // Only the side that was dragged stays as it is.
                    let ((w, h), m) = (self.size(), self.screen());
                    let was = rules::card((m.w as f32 / s, m.h as f32 / s), (self.stage.0, self.stage.1 + HEAD + FOOT), self.dragged);
                    if (w - was.0).abs() > 2.0 {
                        self.dragged.0 = Some(w);
                    }
                    if (h - was.1).abs() > 2.0 {
                        self.dragged.1 = Some(h);
                    }
                    self.paint();
                }
                self.moved_to();
            }
            Ev::Usual(wide) => {
                if wide {
                    self.dragged.0 = None;
                } else {
                    self.dragged.1 = None;
                }
                self.fit();
                self.paint();
            }
            Ev::Dpi => {
                self.scale = unsafe { GetDpiForWindow(hwnd(self.window)) }.max(96) as f32 / 96.0;
                SCALE.set(self.scale);
                self.paint();
            }
            Ev::Move(x, y) => {
                // Windows repeats this whenever something changes below the pointer.
                if std::mem::replace(&mut self.pointer, (x, y)) != (x, y) {
                    self.awake();
                }
                if self.still.is_some_and(|(px, py)| (x - px).abs().max((y - py).abs()) as f32 >= 4.0 * s) {
                    self.still = None;
                }
                if let Some((g, px, py)) = self.grab {
                    let (dx, dy) = ((x - px) as f32 / s, (y - py) as f32 / s);
                    match g {
                        Spot::Seek => self.seek(x as f32 / s),
                        Spot::Volume => self.volume(x as f32 / s),
                        Spot::Body => self.drag(dx, dy),
                        _ => return,
                    }
                    self.grab = Some((g, x, y));
                    return;
                }
                self.point(self.spot(x as f32 / s, y as f32 / s));
            }
            Ev::Leave => self.point(None),
            Ev::Press(x, y) => {
                let (x1, y1) = (x as f32 / s, y as f32 / s);
                let Some(at) = self.spot(x1, y1) else { return };
                self.grab = Some((at, x, y));
                self.still = Some((x, y));
                self.awake();
                match at {
                    Spot::Before => self.step(-1),
                    Spot::After => self.step(1),
                    Spot::Open => self.open(),
                    Spot::Source => {
                        self.source ^= true;
                        self.show(self.path.clone());
                    }
                    Spot::With => self.open_with(),
                    Spot::Reveal => {
                        crate::files::reveal(&self.path, self.files.as_ref());
                        self.close();
                    }
                    Spot::Close => self.close(),
                    Spot::Zoom => self.usual_size((0.0, 0.0)),
                    Spot::PageBefore => self.turn(-1),
                    Spot::PageAfter => self.turn(1),
                    Spot::Play => self.pause(),
                    Spot::Seek => self.seek(x1),
                    Spot::Volume => self.volume(x1),
                    Spot::Sound => {
                        self.habits.muted ^= true;
                        self.sound();
                        self.remember();
                    }
                    Spot::Full => self.fill_screen(self.full.is_none()),
                    Spot::Body if matches!(self.view, View::Media(_)) => {
                        let twice = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
                        // The second of two clicks takes back what the first did.
                        self.pause();
                        if self.clicked.take().is_some_and(|t| t.elapsed() < twice) {
                            if matches!(&self.view, View::Media(m) if m.film.is_some()) {
                                self.fill_screen(self.full.is_none());
                            }
                        } else {
                            self.clicked = Some(Instant::now());
                        }
                    }
                    Spot::Body => self.press(x1, y1),
                }
            }
            Ev::Release => {
                let still = self.still.take().is_some();
                match self.grab.take() {
                    Some((Spot::Volume, ..)) => self.remember(),
                    Some((Spot::Body, x, y)) if still && matches!(self.view, View::Picture { .. }) => {
                        let a = self.area();
                        self.usual_size((x as f32 / s - a.cx(), y as f32 / s - a.cy()));
                    }
                    _ => {}
                }
            }
            Ev::Wheel(by, x, y, aside, ctrl) => self.wheel(by as f32 / 120.0, x as f32 / s, y as f32 / s, aside, ctrl),
            Ev::Key(k, ctrl, shift) => self.key(k, ctrl, shift),
            Ev::Ask(Ask::Key(c), _) => {
                let (k, ctrl, shift) = unchord(c);
                self.key(k, ctrl, shift);
            }
            Ev::Ask(Ask::Focus, _) => self.take_keys(),
            Ev::Ask(Ask::Close, _) if self.full.is_some() => self.fill_screen(false),
            Ev::Ask(Ask::Close, _) | Ev::Close => self.close(),
            Ev::Ask(Ask::Toggle(p), _) if same(&p, &self.path) => self.close(),
            Ev::Ask(Ask::Toggle(p) | Ask::Switch(p), owner) => {
                // Arke says what is selected in it, and Explorer is looked at.
                let new = if owner != 0 && owner != self.window { owner } else { self.owner.load(Relaxed) };
                self.tell((!look::is_explorer(new)).then_some(p.as_str()));
                if owner != 0 && owner != self.window {
                    self.owner.store(owner, Relaxed);
                }
                if !same(&p, &self.path) {
                    self.show(p);
                }
            }
            Ev::News => {
                while let Ok(n) = self.rx.try_recv() {
                    self.news(n);
                }
            }
            Ev::Tick(LATE) => {
                // Better an empty window than none at all, and better the new name than the file before.
                if self.out && self.seen != self.turn {
                    self.facts = None;
                    self.icon = None;
                    self.more.clear();
                    self.set(View::Wait);
                    self.tell_keys();
                }
                self.paint();
                self.appear();
            }
            Ev::Tick(_) => self.paint_over(),
        }
    }
    fn key(&mut self, k: u16, ctrl: bool, shift: bool) {
        let v = VIRTUAL_KEY(k);
        let media = matches!(self.view, View::Media(_));
        if rules::wants(rules::ZOOMS, k, ctrl, shift) {
            let by = match v {
                VK_OEM_PLUS | VK_ADD => 1,
                VK_OEM_MINUS | VK_SUBTRACT => -1,
                _ => 0,
            };
            return self.zoom(by);
        }
        let turn = self.leaves().is_some_and(|l| l.1 > 1);
        let aside = self.place.is_some_and(|p| p.aside);
        match v {
            VK_RETURN if ctrl => self.open_with(),
            VK_RETURN => self.enter(),
            VK_LEFT | VK_RIGHT => {
                let by = if v == VK_LEFT { -1 } else { 1 };
                match () {
                    _ if media => self.skip(by as f64 * 5.0),
                    _ if turn && !aside => self.turn(by),
                    _ => self.step(by),
                }
            }
            VK_K if media => self.pause(),
            VK_F if matches!(&self.view, View::Media(m) if m.film.is_some()) => self.fill_screen(self.full.is_none()),
            VK_BACK => {
                if let Some(p) = std::path::Path::new(&self.path).parent().map(|p| p.to_string_lossy().into_owned()) {
                    self.show(p);
                }
            }
            VK_ESCAPE if self.full.is_some() => self.fill_screen(false),
            VK_ESCAPE | VK_SPACE => self.close(),
            VK_UP => self.up_down(-1),
            VK_DOWN => self.up_down(1),
            VK_PRIOR | VK_NEXT => {
                let by = if v == VK_PRIOR { -1.0 } else { 1.0 };
                if turn {
                    self.turn(by as i32);
                } else {
                    self.scroll(by * self.area().h * 0.9);
                }
            }
            VK_HOME => self.scroll(-1e9),
            VK_END => self.scroll(1e9),
            _ => {}
        }
    }
    fn close(&mut self) {
        // Whatever other programs and the parts of Windows for films take to let go, nothing of this stays behind.
        look::thread("end", || {
            std::thread::sleep(Duration::from_secs(2));
            let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
        });
        // At once; what takes time to let go comes after.
        unsafe {
            look::want(self.window, 0);
            if look::front() == self.window {
                let _ = SetForegroundWindow(hwnd(self.owner.load(Relaxed)));
            }
            let _ = ShowWindow(hwnd(self.window), SW_HIDE);
            let _ = SetWindowTextW(hwnd(self.window), &HSTRING::from(LEAVING));
        }
        self.set(View::Wait);
        unsafe {
            let _ = DestroyWindow(hwnd(self.window));
        }
    }
    fn open(&mut self) {
        util::earn_foreground();
        crate::files::open(&self.path, self.files.as_ref());
        self.close();
    }
    /// Let the user choose the program.
    fn open_with(&mut self) {
        if self.facts.as_ref().is_some_and(|f| !f.folder) {
            util::earn_foreground();
            util::run("rundll32.exe", &format!("shell32.dll,OpenAs_RunDLL {}", self.path), false);
            self.close();
        }
    }
    fn remember(&self) {
        if let Ok(b) = serde_json::to_vec(&self.habits) {
            let _ = std::fs::write(habits(), b);
        }
    }
    fn point(&mut self, at: Option<Spot>) {
        if at != self.hover {
            self.hover = at;
            self.paint_head();
            self.paint_foot();
            self.paint_over();
            if matches!(self.view, View::Card(..)) {
                self.paint_body();
            }
        }
    }
    /// The controls of a film come back when the pointer moves or a key is pressed.
    fn awake(&mut self) {
        let was = self.quiet();
        self.moved = Instant::now();
        if was {
            self.paint_over();
        }
    }
    /// Whether nothing but the film should be seen.
    fn quiet(&self) -> bool {
        let busy = self.grab.is_some() || self.hover.is_some_and(|h| h != Spot::Body);
        matches!(&self.view, View::Media(m) if m.film.is_some() && m.playing()) && !busy && self.moved.elapsed() > QUIET
    }
    fn pause(&mut self) {
        self.awake();
        if let View::Media(m) = &self.view {
            let (at, all) = m.time();
            if all > 0.0 && at >= all - 0.05 {
                self.seek_to(0.0);
            }
            if let View::Media(m) = &self.view {
                let _ = if m.playing() { m.player.Pause() } else { m.player.Play() };
            }
            self.paint_over();
        }
    }
    fn seek(&mut self, x: f32) {
        let Some(b) = self.at(Spot::Seek) else { return };
        if let View::Media(m) = &self.view {
            self.seek_to(m.time().1 * ((x - b.x) / b.w).clamp(0.0, 1.0) as f64);
        }
        self.paint_over();
    }
    /// So many seconds on, or back.
    fn skip(&mut self, by: f64) {
        self.awake();
        if let View::Media(m) = &self.view {
            let (at, all) = m.time();
            self.seek_to((at + by).clamp(0.0, all));
        }
        self.paint_over();
    }
    fn seek_to(&self, seconds: f64) {
        if let View::Media(m) = &self.view {
            let t = TimeSpan { Duration: (seconds * 1e7) as i64 };
            let _ = m.player.PlaybackSession().and_then(|s| s.SetPosition(t));
        }
    }
    fn volume(&mut self, x: f32) {
        let Some(b) = self.at(Spot::Volume) else { return };
        self.habits.volume = ((x - b.x - 6.0) / (b.w - 12.0)).clamp(0.0, 1.0) as f64;
        self.habits.muted = false;
        self.sound();
    }
    fn sound(&self) {
        if let View::Media(m) = &self.view {
            let _ = m.player.SetVolume(self.habits.volume);
            let _ = m.player.SetIsMuted(self.habits.muted);
        }
        self.paint_over();
    }
    /// Show the next file, or the one before: in the order of the window it was chosen in, else by name. However fast the
    /// keys come, each of them counts.
    fn step(&mut self, by: i32) {
        self.steps += by;
        self.go_on();
    }
    fn go_on(&mut self) {
        if self.stepping || self.steps == 0 {
            return;
        }
        self.stepping = true;
        let (by, known) = (std::mem::take(&mut self.steps), self.chosen());
        let (owner, path, wire, told) = (self.owner.load(Relaxed), self.path.clone(), self.wire.clone(), self.told.clone());
        look::thread("step", move || {
            if known && look::is_arke(owner) {
                // It answers by itself, with what is selected then.
                look::step_arke(owner, by);
                wire.send(News::Stepped(Some(path)));
                return;
            }
            let there = if look::is_explorer(owner) { look::step(owner, &path, by, known) } else { None };
            if let Some(Some(p)) = &there {
                *told.lock().unwrap() = Some(p.clone());
            }
            wire.send(News::Stepped(there.unwrap_or_else(|| look::neighbour(&path, by))));
        });
    }
    /// Look into what is chosen in a folder; anything else is opened.
    fn enter(&mut self) {
        match &self.view {
            View::List { items, folder: true, chosen: Some(i), .. } if *i < items.len() => {
                let p = std::path::Path::new(&self.path).join(&items[*i].name).to_string_lossy().into_owned();
                self.show(p);
            }
            _ => self.open(),
        }
    }
    fn up_down(&mut self, by: i32) {
        let a = self.area();
        match &mut self.view {
            View::List { items, folder: true, chosen, at, .. } if !items.is_empty() => {
                let i = chosen.map_or(0, |c| (c as i64 + by as i64).clamp(0, items.len() as i64 - 1) as usize);
                *chosen = Some(i);
                // Into view.
                let y = i as f32 * ROW;
                *at = at.min(y).max(y + ROW + 2.0 * GAP - a.h).max(0.0);
                self.paint_body();
            }
            // As in the list of files.
            _ => self.step(by),
        }
    }
    /// A click on what is shown.
    fn press(&mut self, x: f32, y: f32) {
        let a = self.area();
        let (x, y) = (x - a.x, y - a.y);
        match &mut self.view {
            View::List { items, folder: true, chosen, at, .. } => {
                let i = ((y - GAP + *at) / ROW).floor();
                if i >= 0.0 && (i as usize) < items.len() {
                    *chosen = Some(i as usize);
                    self.enter();
                    // From here on the arrow keys go through that folder.
                    self.take_keys();
                }
            }
            View::Table { t, wide, at, by } if y < GAP + ROW => {
                let mut left = GAP - at.0;
                let hit = wide.iter().position(|w| {
                    left += w;
                    x < left
                });
                let Some(i) = hit else { return };
                let down = *by == Some((i, false));
                t.sort(i, down);
                *by = Some((i, down));
                self.paint_body();
            }
            View::Deck(s) if x < strip(&s.deck) => {
                let i = ((y - GAP + s.strip) / s.tall()).max(0.0) as usize;
                self.go(i);
            }
            View::Deck(_) => self.turn(1),
            View::Pages { sizes, rail: r, .. } if x < rail(sizes.len(), a) => {
                let i = ((y - GAP / 2.0 + r.at) / Rail::tall(sizes)).max(0.0) as usize;
                if i < sizes.len() {
                    self.go(i);
                }
            }
            _ => {}
        }
    }
    /// Show this page or slide.
    fn go(&mut self, i: usize) {
        let h = self.area().h;
        match &mut self.view {
            View::Deck(s) => {
                s.at = i.min(s.deck.slides.len().saturating_sub(1));
                // Its small picture comes into view, with those around it.
                let (y, tall) = (s.at as f32 * s.tall(), s.tall());
                s.strip = s.strip.min(y - tall).max(y + 2.0 * tall + GAP - h);
                s.settle(h);
            }
            View::Pages { sizes, page, at, rail, .. } => {
                *page = i.min(sizes.len().saturating_sub(1));
                at.1 = 0.0;
                let (y, tall) = (*page as f32 * Rail::tall(sizes), Rail::tall(sizes));
                rail.at = rail.at.min(y - tall).max(y + 2.0 * tall + GAP - h);
                rail.settle(sizes, h);
            }
            _ => return,
        }
        self.paint_body();
        self.paint_over();
    }
    /// One page or slide on, or back.
    fn turn(&mut self, by: i32) {
        if let Some((i, n)) = self.leaves() {
            let to = i.saturating_add_signed(by as isize).min(n.saturating_sub(1));
            if to != i {
                self.go(to);
            }
        }
    }
    /// The wheel turns pages, one for each step of it. A page larger than the stage is read to its end first.
    fn turn_wheel(&mut self, by: f32) {
        let (a, paper) = (self.area(), self.paper());
        if let View::Pages { sizes, page, at, .. } = &mut self.view {
            let free = leaf_at(sizes, *page, a, self.large, paper, *at).1 .1;
            let edge = if by < 0.0 { at.1 >= free - 0.5 } else { at.1 <= 0.5 };
            if !edge {
                at.1 = (at.1 - by * 90.0).clamp(0.0, free);
                self.turned = 0.0;
                return self.paint_body();
            }
        }
        self.turned -= by;
        if self.turned.abs() < 1.0 {
            return;
        }
        let (n, was) = (self.turned.trunc() as i32, self.leaves());
        self.turned = 0.0;
        self.turn(n);
        if n < 0 && self.leaves() != was {
            // Backwards it is read from its end.
            self.scroll(1e6);
        }
    }
    /// From what fits to the real size of a picture, with this point in the middle, and back. Text and pages: the usual size.
    fn usual_size(&mut self, at: (f32, f32)) {
        let a = self.area();
        match &mut self.view {
            View::Picture { b, size, real, zoom, .. } => {
                let shown = shown(b, *size, a);
                *zoom = zoom.toggled(*real / shown.0.max(0.01), at).moved(0.0, 0.0, shown, (a.w, a.h));
                self.paint_body();
                self.paint_over();
            }
            _ => self.zoom(0),
        }
    }
    /// One step larger or smaller, or as usual.
    fn zoom(&mut self, by: i32) {
        match &self.view {
            View::Picture { .. } if by == 0 => {
                if let View::Picture { zoom, .. } = &mut self.view {
                    *zoom = Zoom::default();
                }
                self.paint_body();
                self.paint_over();
            }
            View::Picture { .. } => self.zoom_picture(by as f32, (0.0, 0.0)),
            View::Text(_) | View::Web(..) | View::Pages { .. } => {
                self.large = rules::resize(self.large, by);
                match &self.view {
                    View::Text(h) => zoom_text(*h, self.large),
                    View::Web(Some(p), ..) => p.zoom(self.large as f64),
                    _ => {}
                }
                self.fit();
                self.paint();
            }
            _ => {}
        }
    }
    fn zoom_picture(&mut self, steps: f32, at: (f32, f32)) {
        let a = self.area();
        if let View::Picture { b, size, real, zoom, .. } = &mut self.view {
            let shown = shown(b, *size, a);
            // Up to sixteen times what it really is.
            *zoom = zoom.at(1.2f32.powf(steps), at, 16.0 * *real / shown.0.max(0.01)).moved(0.0, 0.0, shown, (a.w, a.h));
            self.paint_body();
            self.paint_over();
        }
    }
    fn wheel(&mut self, by: f32, x: f32, y: f32, aside: bool, ctrl: bool) {
        let a = self.area();
        // Two fingers on a touchpad arrive as many small steps with Ctrl.
        let fine = if ctrl && by.abs() < 1.0 { by * 3.0 } else { by };
        match &mut self.view {
            View::Picture { .. } => self.zoom_picture(fine, (x - a.cx(), y - a.cy())),
            View::Text(_) | View::Pages { .. } if ctrl => {
                self.turned += fine;
                let n = self.turned.trunc();
                self.turned -= n;
                if n != 0.0 {
                    self.zoom(n as i32);
                }
            }
            View::Pages { at, .. } if aside => {
                at.0 -= by * 90.0;
                self.scroll(0.0);
            }
            View::Pages { sizes, rail: r, .. } if x < rail(sizes.len(), a) => {
                r.at -= by * 90.0;
                r.settle(sizes, a.h);
                self.paint_body();
            }
            View::Pages { .. } => self.turn_wheel(by),
            View::Deck(s) if x >= strip(&s.deck) => self.turn_wheel(by),
            View::Deck(s) => {
                s.strip -= by * 90.0;
                s.settle(a.h);
                self.paint_body();
            }
            View::Table { .. } if aside => self.slide_table(by * 90.0, 0.0),
            View::Text(h) => unsafe {
                let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE, ..Default::default() };
                let _ = GetScrollInfo(*h, SB_VERT, &mut i);
                let mut p = POINT::default();
                SendMessageW(*h, EM_GETSCROLLPOS, None, Some(LPARAM(&mut p as *mut _ as isize)));
                p.y = (p.y - (by * 90.0 * self.scale) as i32).clamp(0, (i.nMax - i.nPage as i32 + 1).max(0));
                SendMessageW(*h, EM_SETSCROLLPOS, None, Some(LPARAM(&p as *const _ as isize)));
            },
            _ => self.scroll(-by * 90.0),
        }
    }
    fn slide_table(&mut self, dx: f32, dy: f32) {
        let a = self.area();
        if let View::Table { t, wide, at, .. } = &mut self.view {
            let (w, h) = (wide.iter().sum::<f32>() + 2.0 * GAP, (t.rows.len() + 1) as f32 * ROW + 2.0 * GAP);
            *at = ((at.0 - dx).clamp(0.0, (w - a.w).max(0.0)), (at.1 - dy).clamp(0.0, (h - a.h).max(0.0)));
        }
        self.paint_body();
    }
    fn drag(&mut self, dx: f32, dy: f32) {
        let (a, x) = (self.area(), self.pointer.0 as f32 / self.scale);
        match &mut self.view {
            // Among the small pages there is nothing to drag.
            View::Pages { sizes, .. } if x < rail(sizes.len(), a) => {}
            View::Picture { b, size, zoom, .. } if zoom.by > 1.0 => {
                let shown = shown(b, *size, a);
                *zoom = zoom.moved(dx, dy, shown, (a.w, a.h));
                self.paint_body();
            }
            View::Pages { at, .. } => {
                at.0 -= dx;
                self.scroll(-dy);
            }
            View::Table { .. } => self.slide_table(dx, dy),
            _ => {}
        }
    }
    fn scroll(&mut self, by: f32) {
        let (a, paper) = (self.area(), self.paper());
        match &mut self.view {
            // To the first or the last one.
            View::Pages { .. } | View::Deck(_) if by.abs() >= 1e9 => return self.go(if by < 0.0 { 0 } else { usize::MAX }),
            View::Pages { sizes, page, at, rail, .. } => {
                rail.settle(sizes, a.h);
                let free = leaf_at(sizes, *page, a, self.large, paper, *at).1;
                *at = (at.0.clamp(0.0, free.0), (at.1 + by).clamp(0.0, free.1));
            }
            View::Deck(s) => s.settle(a.h),
            View::List { items, at, .. } => {
                let tall = items.len() as f32 * ROW + 2.0 * GAP;
                *at = (*at + by).clamp(0.0, (tall - a.h).max(0.0));
            }
            View::Table { .. } => return self.slide_table(0.0, -by),
            View::Web(Some(p), ..) => {
                if by != 0.0 {
                    p.scroll(if by.abs() >= 1e9 { by * f32::INFINITY } else { by / a.h.max(1.0) });
                }
                return;
            }
            View::Text(h) => {
                let how = match by {
                    b if b <= -1e9 => SB_TOP,
                    b if b >= 1e9 => SB_BOTTOM,
                    b if b < 0.0 => SB_PAGEUP,
                    b if b > 0.0 => SB_PAGEDOWN,
                    _ => return,
                };
                unsafe { SendMessageW(*h, WM_VSCROLL, Some(WPARAM(how.0 as usize)), Some(LPARAM(0))) };
                return;
            }
            _ => return,
        }
        self.paint_body();
    }

    // Painting.

    fn paint(&mut self) {
        let (w, h) = self.size();
        let _ = self.ground.SetSize(Vector2 { X: w * self.scale, Y: h * self.scale });
        let _ = self.back.SetColor(shade(match &self.view {
            View::Media(_) => Color::BLACK,
            View::Picture { .. } | View::Pages { .. } | View::Deck(_) => self.tones.stage,
            View::Text(_) if self.sheet().is_some() => self.tones.stage,
            View::Text(_) => self.tones.paper,
            _ => self.pal.solid,
        }));
        self.paint_head();
        self.scroll(0.0);
        self.paint_body();
        self.paint_foot();
        self.paint_over();
        let a = self.area();
        let i = self.inside();
        match &self.view {
            View::Text(h) => self.put(*h, i),
            View::Web(p, h, _) => {
                self.put(*h, i);
                if let Some(p) = p {
                    p.resize();
                }
            }
            View::Guest(g, h) => {
                self.put(*h, i);
                if let Some(g) = g {
                    g.resize(self.px(i.w), self.px(i.h));
                }
            }
            View::Media(Media { player, film: Some((v, _)), .. }) => {
                let (w, h) = (a.w * self.scale, a.h * self.scale);
                let _ = v.SetSize(Vector2 { X: w, Y: h });
                let _ = v.SetOffset(Vector3 { X: 0.0, Y: a.y * self.scale, Z: 0.0 });
                let _ = player.SetSurfaceSize(Size { Width: w, Height: h });
            }
            _ => {}
        }
    }
    fn layer_at(&self, l: &Layer, a: Rect, draw: impl FnOnce(&mut Painter)) {
        let _ = l.visual.SetOffset(Vector3 { X: a.x * self.scale, Y: (a.y * self.scale).round(), Z: 0.0 });
        if l.paint(a.w.max(1.0), a.h.max(1.0), self.scale, draw).is_err() && self.gfx.recover() {
            // The graphics device went away. The next event paints again.
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.window)), WM_SIZE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// A button that is only a sign. `can`: it would do something.
    fn sign(&self, p: &Painter, s: Spot, glyph: char, r: Rect, can: bool) {
        let c = self.pal;
        let on = can && self.hover == Some(s);
        if on {
            p.fill(r, 6.0, c.track);
        }
        p.icon(glyph, r, 14.0, if on { c.text } else { c.dim.alpha(if can { c.dim.a } else { 0.3 }) });
    }
    fn paint_head(&self) {
        let _ = self.head.visual.SetIsVisible(self.full.is_none());
        if self.full.is_some() {
            return;
        }
        let c = self.pal;
        let line = |size, weight, color| TextStyle { size, weight, align: Align::Left, color, wrap: false };
        let spots: Vec<_> = self.spots().into_iter().filter(|s| s.1.y < HEAD).collect();
        let left = spots.iter().map(|s| s.1.x).fold(self.size().0, f32::min);
        BUTTONS.set(self.size().0 - left + 6.0);
        self.layer_at(&self.head, rect(0.0, 0.0, self.size().0, HEAD), |p| {
            let all = p.area();
            p.fill(all, 0.0, c.solid);
            p.fill(rect(0.0, HEAD - 1.0, all.w, 1.0), 0.0, c.line);
            let i = rect(16.0, 0.0, 20.0, HEAD).center(20.0, 20.0);
            match &self.icon {
                Some(b) => p.image_fit(b, i, 1.0),
                None => p.icon(g::FILE, i, 18.0, c.dim),
            }
            let a = rect(48.0, 0.0, (left - 60.0).max(1.0), HEAD);
            p.text(file_name(&self.path), rect(a.x, 4.0, a.w, 21.0), line(14.0, 600, c.text));
            p.text(&self.about(), rect(a.x, 25.0, a.w, 17.0), line(12.0, 400, c.faint));
            for (s, r) in spots {
                match s {
                    Spot::Open => {
                        if self.hover == Some(s) {
                            p.fill(r, 6.0, c.track);
                        }
                        p.stroke(r, 6.0, 1.0, c.text.alpha(0.18));
                        p.text(tr("Open"), r, TextStyle { align: Align::Center, ..line(13.0, 400, c.text) });
                    }
                    Spot::Source => self.sign(p, s, if self.source { g::GLOBE } else { g::CODE }, r, true),
                    Spot::With => self.sign(p, s, g::WITH, r, true),
                    Spot::Reveal => self.sign(p, s, g::FOLDER, r, true),
                    Spot::Close => {
                        p.fill(rect(r.x - 7.0, r.cy() - 8.0, 1.0, 16.0), 0.0, c.text.alpha(0.12));
                        self.sign(p, s, g::CLOSE, r, true);
                    }
                    _ => {}
                }
            }
        });
    }
    /// What it is, how large, from when.
    fn about(&self) -> String {
        let Some(f) = &self.facts else { return String::new() };
        let size = if f.folder { String::new() } else { bytes(f.size) };
        let day = f.changed.map(|t| Date::from_days(t.div_euclid(86400))).map(|d| format!("{} {}", long_date(d), d.y)).unwrap_or_default();
        [&f.sort, &size, &self.more, &day].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(DOT)
    }
    fn paint_foot(&self) {
        let _ = self.foot.visual.SetIsVisible(self.full.is_none());
        if self.full.is_some() {
            return;
        }
        let ((w, h), c) = (self.size(), self.pal);
        let spots: Vec<_> = self.spots().into_iter().filter(|s| s.1.y >= h - FOOT).map(|(s, r)| (s, r.offset(0.0, FOOT - h))).collect();
        let left = spots.iter().map(|s| s.1.x).fold(w, f32::min);
        self.layer_at(&self.foot, rect(0.0, h - FOOT, w, FOOT), |p| {
            let all = p.area();
            p.fill(all, 0.0, c.solid);
            p.fill(rect(0.0, 0.0, all.w, 1.0), 0.0, c.line);
            let line = |align, color| TextStyle { size: 12.0, weight: 400, align, color, wrap: false };
            // As many keys as there is room for.
            let mut x = 16.0;
            for (keys, what) in self.keys() {
                let caps: Vec<f32> = keys.iter().map(|k| (p.measure(k, 12.0, 400) + 12.0).ceil().max(20.0)).collect();
                let words = p.measure(what, 12.0, 400).ceil() + 2.0;
                if x + caps.iter().map(|w| w + 4.0).sum::<f32>() + 2.0 + words > left - 12.0 {
                    break;
                }
                for (k, wide) in keys.iter().zip(caps) {
                    let r = rect(x, (FOOT - 18.0) / 2.0, wide, 18.0);
                    p.fill(r, 4.0, c.track);
                    p.text(k, r, line(Align::Center, c.dim));
                    x += wide + 4.0;
                }
                p.text(what, rect(x + 2.0, 0.0, words, FOOT), line(Align::Left, c.faint));
                x += 2.0 + words + 16.0;
            }
            let (mut from, mut to) = (0.0, 0.0);
            for (s, r) in spots {
                match s {
                    Spot::Before => {
                        self.sign(p, s, g::UP, r, self.place.is_none_or(|p| p.at > 0));
                        from = r.right();
                    }
                    Spot::After => {
                        self.sign(p, s, g::DOWN, r, self.place.is_none_or(|p| p.at + 1 < p.of));
                        to = r.x;
                    }
                    Spot::Zoom => {
                        p.fill(r, r.h / 2.0, if self.hover == Some(s) { c.text.alpha(0.14) } else { c.track });
                        p.text(&self.zoomed().unwrap_or_default(), r, line(Align::Center, c.dim));
                    }
                    _ => {}
                }
            }
            p.text(&self.position(), rect(from, 0.0, to - from, FOOT), line(Align::Center, c.dim));
        });
    }
    /// What floats at the bottom of the stage.
    fn paint_over(&self) {
        let (a, c) = (self.area(), self.pal);
        let media = matches!(self.view, View::Media(_));
        let any = media || self.leaf().is_some() || self.zoomed().is_some() && !matches!(self.view, View::Text(_));
        let show = any && !self.quiet();
        let _ = self.over.visual.SetIsVisible(show);
        if !show {
            return;
        }
        let tall = if media { CONTROLS } else { PILL + 2.0 * GAP }.min(a.h);
        let at = rect(a.x, a.bottom() - tall, a.w, tall);
        let spots: Vec<_> = self.spots().into_iter().filter(|s| s.1.y >= at.y && s.1.bottom() <= at.bottom()).map(|(s, r)| (s, r.offset(-at.x, -at.y))).collect();
        let find = |s: Spot| spots.iter().find(|x| x.0 == s).map(|x| x.1);
        let line = |color| TextStyle { size: 12.0, weight: 400, align: Align::Center, color, wrap: false };
        self.layer_at(&self.over, at, |p| {
            if let View::Media(m) = &self.view {
                return self.controls(p, m, &find);
            }
            let pill = |p: &Painter, r: Rect| {
                for (i, dark) in [(3.0, 0.05), (2.0, 0.07), (1.0, 0.09)] {
                    p.fill(r.inset(-i, -i).offset(0.0, 1.0), r.h, Color::BLACK.alpha(dark));
                }
                p.fill(r, r.h / 2.0, c.solid);
                p.stroke(r, r.h / 2.0, 1.0, c.line);
            };
            if let (Some(l), Some(r), Some(words), Some((i, n))) = (find(Spot::PageBefore), find(Spot::PageAfter), self.leaf(), self.leaves()) {
                pill(p, rect(l.x - 2.0, l.y - 2.0, r.right() - l.x + 4.0, PILL));
                for (s, r, gl, can) in [(Spot::PageBefore, l, g::LEFT, i > 0), (Spot::PageAfter, r, g::RIGHT, i + 1 < n)] {
                    let on = can && self.hover == Some(s);
                    if on {
                        p.circle(r.cx(), r.cy(), BUTTON / 2.0, c.track);
                    }
                    p.icon(gl, r, 12.0, if on { c.text } else { c.dim.alpha(if can { c.dim.a } else { 0.3 }) });
                }
                p.text(&words, rect(l.right(), l.y, r.x - l.right(), l.h), line(c.dim));
            }
            if let (Some(r), Some(words)) = (find(Spot::Zoom), self.zoomed()) {
                pill(p, r);
                let on = self.hover == Some(Spot::Zoom);
                if on {
                    p.fill(r.inset(2.0, 2.0), r.h, c.track);
                }
                p.text(&words, r, line(if on { c.text } else { c.dim }));
            }
        });
    }
    /// Light on dark in both themes, as they lie on the film.
    fn controls(&self, p: &Painter, m: &Media, find: &dyn Fn(Spot) -> Option<Rect>) {
        let (ink, dim) = (Color::WHITE, Color::WHITE.alpha(0.8));
        let all = p.area();
        p.fill_gradient(all, 0.0, &[(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK.alpha(0.6))], false);
        let (at, whole) = m.time();
        let slider = |r: Rect, part: f32, s: Spot| {
            let on = self.hover == Some(s) || matches!(self.grab, Some((g, ..)) if g == s);
            let t = rect(r.x, r.cy() - 2.0, r.w, 4.0);
            p.fill(t, 2.0, ink.alpha(0.3));
            p.fill(rect(t.x, t.y, t.w * part, t.h), 2.0, if s == Spot::Seek { self.pal.accent } else { ink });
            if on || s == Spot::Volume {
                p.circle(t.x + t.w * part, t.cy(), 6.0, ink);
            }
        };
        let sign = |s: Spot, gl: char| {
            if let Some(r) = find(s) {
                if self.hover == Some(s) {
                    p.fill(r, 6.0, ink.alpha(0.15));
                }
                p.icon(gl, r, 15.0, ink);
            }
        };
        if let Some(r) = find(Spot::Seek) {
            slider(r, if whole > 0.0 { (at / whole).clamp(0.0, 1.0) as f32 } else { 0.0 }, Spot::Seek);
        }
        sign(Spot::Play, if m.playing() { g::PAUSE } else { g::PLAY });
        if let Some(r) = find(Spot::Play) {
            let s = format!("{} / {}", clock(at as i64), clock(whole as i64));
            p.text(&s, rect(r.right() + 8.0, r.y, 200.0, r.h), TextStyle { size: 12.0, weight: 400, align: Align::Left, color: dim, wrap: false });
        }
        let loud = if self.habits.muted { 0.0 } else { self.habits.volume as f32 };
        sign(Spot::Sound, if loud == 0.0 { g::MUTE } else { g::VOLUME[(loud * 3.0).ceil() as usize] });
        if let Some(r) = find(Spot::Volume) {
            slider(r.inset(6.0, 0.0), loud, Spot::Volume);
        }
        sign(Spot::Full, if self.full.is_some() { g::SMALLER } else { g::FULL });
    }
    fn paint_body(&mut self) {
        let (a, c, scale) = (self.area(), self.pal, self.scale);
        let (turn, wire) = (self.turn, self.wire.clone());
        let (large_as, paper) = (self.large, self.paper());
        if let View::Pages { from, sizes, ready, asked, wide, page, rail: r, .. } = &mut self.view {
            // The pages of a comic have the size they have, those of a PDF are drawn to measure.
            let drawn = matches!(from, Source::Pdf(_));
            if let Source::Comic(c) = from {
                c.now.store(*page, Relaxed);
            }
            // As sharp as it is shown, within reason.
            let sharp = |i: usize| {
                let r = leaf_at(sizes, i, a, large_as, paper, (0.0, 0.0)).0;
                (r.w * scale * (PAGE / (r.w.max(r.h) * scale)).min(1.0)).round().max(1.0) as u32
            };
            let w = sharp(*page);
            if *wide != w {
                // The old ones stay until the sharp ones come.
                *wide = w;
                asked.clear();
            }
            // The one shown first, then its neighbours.
            let near: Vec<usize> = [Some(*page), page.checked_add(1), page.checked_sub(1)].into_iter().flatten().filter(|i| *i < sizes.len()).collect();
            ready.retain(|i, _| near.contains(i));
            let missing: Vec<(usize, u32)> = near.iter().map(|i| (*i, sharp(*i))).filter(|(i, w)| ready.get(i).is_none_or(|b| drawn && b.w.abs_diff(*w) > 2) && asked.insert(*i)).collect();
            if !missing.is_empty() {
                let (from, wire) = (from.clone(), wire.clone());
                look::thread("pages", move || {
                    for (i, w) in missing {
                        let p = match &from {
                            Source::Pdf(p) => p.page(i, w).ok(),
                            Source::Comic(c) => c.page(i),
                        };
                        if !wire.send(News::Page(turn, i, p)) {
                            return;
                        }
                    }
                });
            }
            if rail(sizes.len(), a) > 0.0 {
                let tall = Rail::tall(sizes);
                let first = (r.at / tall) as usize;
                let last = (((r.at + a.h) / tall) as usize).min(sizes.len() - 1);
                r.eye.store(first, Relaxed);
                r.ready.retain(|i, _| i + AROUND >= first && *i <= last + AROUND);
                let need: Vec<usize> = (first..=last).filter(|i| !r.ready.contains_key(i) && r.asked.insert(*i)).collect();
                if !need.is_empty() {
                    let (from, wire, eye) = (from.clone(), self.wire.clone(), r.eye.clone());
                    let (w, side) = ((LEAF * scale) as u32, (Rail::leaf(sizes).max(LEAF) * scale) as u32);
                    look::thread("leaves", move || {
                        for i in need {
                            let wanted = || i.abs_diff(eye.load(Relaxed)) <= AROUND;
                            let p = match &from {
                                _ if !wanted() => None,
                                Source::Pdf(p) => p.page(i, w).ok(),
                                Source::Comic(c) => c.small(i, side, wanted),
                            };
                            if !wire.send(News::Leaf(turn, i, p)) {
                                return;
                            }
                        }
                    });
                }
            }
        }
        if let View::Deck(s) = &mut self.view {
            let tall = s.tall();
            let w = (large(&s.deck, a).w * scale).round().max(1.0) as u32;
            if s.wide != w {
                s.wide = w;
                s.large.clear();
                s.asked.clear();
            }
            let (now, strip) = (s.at, s.strip);
            s.large.retain(|i, _| i.abs_diff(now) <= 1);
            // The one shown first, then its neighbours, then the small ones in view.
            let all = s.deck.slides.len();
            let mut need: Vec<usize> = [Some(now), now.checked_add(1), now.checked_sub(1)].into_iter().flatten().filter(|i| *i < all && !s.large.contains_key(i)).collect();
            need.extend(((strip / tall) as usize..all).take_while(|i| *i as f32 * tall < strip + a.h).filter(|i| !s.small.contains_key(i)));
            need.retain(|i| s.asked.insert(*i));
            if !need.is_empty() {
                let (deck, file, wire) = (s.deck.clone(), s.file.clone(), wire.clone());
                look::thread("slides", move || {
                    let Some(z) = Zip::open(&file) else { return };
                    for i in need {
                        let names = deck::pictures(&deck.slides[i]);
                        let pics = names.into_iter().filter_map(|n| Some((n.to_string(), image::decode(&z.read(n)?, 1800).ok()?))).collect();
                        if !wire.send(News::Slide(turn, i, pics)) {
                            return;
                        }
                    }
                });
            }
        }
        let (sheet, empty) = (self.sheet(), matches!(self.view, View::Card(..)).then(|| self.empty()));
        let center = |size, weight, color| TextStyle { size, weight, align: Align::Center, color, wrap: false };
        self.layer_at(&self.body, a, |p| {
            let r = p.area();
            match &self.view {
                View::Wait | View::Web(_, _, false) => p.text(tr("Loading…"), r, center(13.0, 400, c.faint)),
                View::Picture { b, size, zoom, clear, .. } => {
                    let (w, h) = shown(b, *size, a);
                    let to = r.center(w * zoom.by, h * zoom.by).offset(zoom.x, zoom.y);
                    p.clip(r);
                    if *clear {
                        chequer(p, to);
                    }
                    p.image_fit(b, to, 1.0);
                    p.unclip();
                }
                View::Pages { from, sizes, ready, page, at, rail: small, .. } => {
                    let q = leaf_at(sizes, *page, a, large_as, paper, *at).0;
                    let blank = if matches!(from, Source::Pdf(_)) { Color::WHITE } else { c.track };
                    let left = rail(sizes.len(), a);
                    p.clip(rect(left, 0.0, r.w - left, r.h));
                    under(p, q);
                    p.fill(q, 4.0, blank);
                    // Until it is sharp, the small one does.
                    if let Some(b) = ready.get(page).or(small.ready.get(page)) {
                        p.image(b, q, 4.0, 1.0);
                    }
                    p.unclip();
                    if left > 0.0 {
                        let (tall, leaf) = (Rail::tall(sizes), Rail::leaf(sizes));
                        for (i, size) in sizes.iter().enumerate().take(((small.at + r.h) / tall) as usize + 1).skip((small.at / tall) as usize) {
                            let y = GAP + i as f32 * tall - small.at;
                            let on = i == *page;
                            let b = small.ready.get(&i);
                            let (w, h) = b.map_or(*size, |b| (b.w as f32, b.h as f32));
                            let k = (LEAF / w).min(leaf / h);
                            let q = rect((left - LEAF) / 2.0 + 2.0, y, LEAF, leaf).center(w * k, h * k);
                            if on {
                                p.stroke(q.inset(-4.0, -4.0), 5.0, 2.5, c.accent);
                            }
                            p.fill(q, 2.0, blank);
                            if let Some(b) = b {
                                p.image_part(b, q, [0.0; 4]);
                            }
                            p.stroke(q, 2.0, 1.0, c.line);
                            p.text(&(i + 1).to_string(), rect(2.0, y + leaf + 3.0, left, 16.0), center(11.0, if on { 600 } else { 400 }, if on { c.text } else { c.faint }));
                        }
                    }
                }
                View::List { items, all, at, chosen, .. } => {
                    if items.is_empty() {
                        p.text(tr("Nothing in here"), r, center(13.0, 400, c.faint));
                    }
                    for (i, it) in items.iter().enumerate() {
                        let q = rect(GAP, GAP + i as f32 * ROW - at, r.w - 2.0 * GAP, ROW);
                        if !p.sees(q) {
                            continue;
                        }
                        if *chosen == Some(i) {
                            p.fill(q, 8.0, c.accent.alpha(0.3));
                        } else if i % 2 == 0 {
                            p.fill(q, 8.0, c.card);
                        }
                        let mut q = q.inset(10.0, 0.0);
                        p.icon(if it.folder { g::FOLDER } else { g::FILE }, q.cut_left(18.0), 14.0, if it.folder { c.accent } else { c.dim });
                        q.cut_left(10.0);
                        let s = q.cut_right(90.0);
                        if !it.folder {
                            p.text(&bytes(it.size), s, TextStyle { size: 12.0, weight: 400, align: Align::Right, color: c.dim, wrap: false });
                        }
                        p.text(&it.name, q, TextStyle { size: 13.0, weight: 400, align: Align::Left, color: c.text, wrap: false });
                    }
                    let end = GAP + items.len() as f32 * ROW - at;
                    if *all > items.len() && end < r.h {
                        p.text("…", rect(0.0, end - 4.0, r.w, GAP + 4.0), center(13.0, 600, c.dim));
                    }
                }
                View::Table { t, wide, at, by } => {
                    let line =
                        |color, right: bool, weight| TextStyle { size: if weight > 400 { 12.5 } else { 13.0 }, weight, align: if right { Align::Right } else { Align::Left }, color, wrap: false };
                    let one = |s: &str| s.replace(['\r', '\n'], " ");
                    let top = GAP + ROW;
                    p.clip(rect(0.0, top, r.w, r.h - top));
                    for (i, row) in t.rows.iter().enumerate().skip((at.1 / ROW) as usize).take((r.h / ROW) as usize + 2) {
                        let y = top + i as f32 * ROW - at.1;
                        if i % 2 == 0 {
                            p.fill(rect(GAP, y, r.w - 2.0 * GAP, ROW), 6.0, c.card);
                        }
                        let mut x = GAP - at.0;
                        for (j, cell) in row.iter().enumerate() {
                            let q = rect(x + 10.0, y, wide[j] - 20.0, ROW);
                            if p.sees(q) && !cell.is_empty() {
                                p.text(&one(cell), q, line(c.text, t.numbers[j], 400));
                            }
                            x += wide[j];
                        }
                    }
                    p.unclip();
                    // The names stay when the rows go.
                    p.fill(rect(GAP, GAP / 2.0, r.w - 2.0 * GAP, ROW), 8.0, c.track);
                    let mut x = GAP - at.0;
                    for (j, name) in t.head.iter().enumerate() {
                        let mut q = rect(x + 10.0, GAP / 2.0, wide[j] - 20.0, ROW);
                        if p.sees(q) {
                            if let Some((_, down)) = by.filter(|b| b.0 == j) {
                                p.icon(if down { g::DOWN } else { g::UP }, q.cut_right(12.0), 9.0, c.accent);
                                q.cut_right(4.0);
                            }
                            p.text(&one(name), q, line(c.text, t.numbers[j], 600));
                        }
                        x += wide[j];
                    }
                }
                View::Deck(s) => {
                    if strip(&s.deck) > 0.0 {
                        for i in 0..s.deck.slides.len() {
                            let q = rect((STRIP - SMALL) / 2.0 + 4.0, GAP + i as f32 * s.tall() - s.strip, SMALL, s.tall() - GAP);
                            if !p.sees(q) {
                                continue;
                            }
                            if i == s.at {
                                p.stroke(q.inset(-4.0, -4.0), 5.0, 2.5, c.accent);
                            }
                            match s.small.get(&i) {
                                Some(b) => p.image_part(b, q, [0.0; 4]),
                                None => p.fill(q, 2.0, c.track),
                            }
                        }
                    }
                    let q = large(&s.deck, a);
                    under(p, q);
                    // Until it is sharp, the small one does.
                    match s.large.get(&s.at).or(s.small.get(&s.at)) {
                        Some(b) => p.image_part(b, q, [0.0; 4]),
                        None => p.fill(q, 2.0, c.track),
                    }
                }
                View::Media(m) if m.film.is_none() => match &m.art {
                    Some(b) => p.image_fit(b, r.inset(0.0, CONTROLS / 2.0).center((r.w - 48.0).min(260.0), (r.h - CONTROLS).clamp(1.0, 260.0)), 1.0),
                    None => p.icon(g::SPEAKER, r, 72.0, Color::WHITE.alpha(0.7)),
                },
                View::Card(b, why) => {
                    let Some((icon, title, detail, open)) = empty.map(|e| (e.0.offset(-a.x, -a.y), e.1.offset(-a.x, -a.y), e.2.offset(-a.x, -a.y), e.3.offset(-a.x, -a.y))) else { return };
                    match b.as_ref().or(self.icon.as_ref()) {
                        Some(b) => p.image_fit(b, icon, 1.0),
                        None => p.icon(g::FILE, icon, 64.0, c.dim),
                    }
                    p.text(tr("No preview available"), title, center(15.0, 600, c.text));
                    let known = || self.facts.as_ref().map(|f| if f.folder { f.sort.clone() } else { format!("{}{DOT}{}", f.sort, bytes(f.size)) }).unwrap_or_default();
                    p.text(&if why.is_empty() { known() } else { why.to_string() }, detail, center(12.0, 400, c.faint));
                    p.fill(open, 6.0, if self.hover == Some(Spot::Open) { c.accent.mix(c.text, 0.12) } else { c.accent });
                    p.text(tr("Open"), open, center(13.0, 600, c.on_accent));
                }
                View::Text(_) => {
                    if let Some(s) = sheet.map(|s| s.offset(-a.x, -a.y)) {
                        p.fill(s, 12.0, self.tones.sheet);
                        p.stroke(s, 12.0, 1.0, c.line);
                    }
                }
                View::Guest(..) | View::Web(..) | View::Media(_) => {}
            }
        });
    }
}

/// Small files are told apart by it.
fn bytes(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else {
        crate::ui::bytes(n)
    }
}
fn bitmap(p: Pixels) -> Rc<Bitmap> {
    Bitmap::new(p.w, p.h, p.bgra)
}
/// How large a picture is where it fits as a whole; a small one is not blown up.
fn shown(b: &Bitmap, size: (f32, f32), a: Rect) -> (f32, f32) {
    let (w, h) = (b.w as f32, b.h as f32);
    let k = (a.w / w).min(a.h / h).min(size.0 / w);
    (w * k, h * k)
}
/// How much room the small slides take; a single one needs none.
fn strip(d: &Deck) -> f32 {
    if d.slides.len() > 1 {
        STRIP
    } else {
        0.0
    }
}
/// The place of the slide that is shown, in the area for it.
fn large(d: &Deck, a: Rect) -> Rect {
    let left = strip(d);
    let low = if left > 0.0 { LOW } else { PAD };
    let r = rect(left + PAD, PAD, (a.w - left - 2.0 * PAD).max(1.0), (a.h - PAD - low).max(1.0));
    let k = (r.w / d.size.0).min(r.h / d.size.1).max(0.01);
    r.center(d.size.0 * k, d.size.1 * k)
}
/// How much room the small pages take; a single one needs none.
fn rail(pages: usize, a: Rect) -> f32 {
    if pages > 1 && a.w >= NARROW {
        RAIL
    } else {
        0.0
    }
}
/// The place of a page on the stage where it fits as a whole at the usual size, and how far it can be scrolled if it does
/// not. `at` is how far it is, `paper` how much larger than it really is it may be shown at the usual size.
fn leaf_at(sizes: &[(f32, f32)], i: usize, a: Rect, large: f32, paper: f32, at: (f32, f32)) -> (Rect, (f32, f32)) {
    let (w, h) = sizes.get(i).copied().unwrap_or((1.0, 1.0));
    let low = if sizes.len() > 1 { LOW } else { PAD };
    let left = rail(sizes.len(), a);
    let (aw, ah) = ((a.w - left - 2.0 * PAD).max(1.0), (a.h - PAD - low).max(1.0));
    let k = (aw / w).min(ah / h).min(paper) * large;
    let (w, h) = (w * k, h * k);
    let free = ((w - aw).max(0.0), (h - ah).max(0.0));
    let put = |room: f32, long: f32, free: f32, at: f32| PAD + if free > 0.0 { -at.clamp(0.0, free) } else { (room - long) / 2.0 };
    (rect(left + put(aw, w, free.0, at.0), put(ah, h, free.1, at.1), w, h), free)
}
/// Lines that go on in the next one if there is no room.
fn prose(path: &str) -> bool {
    matches!(extension(path).as_str(), "txt" | "log" | "srt" | "vtt" | "rst" | "tex")
}
/// A soft shadow, so that a sheet lies on the stage.
fn under(p: &Painter, q: Rect) {
    for (i, dark) in [(5.0, 0.03), (3.0, 0.05), (1.0, 0.09)] {
        p.fill(q.inset(-i, -i).offset(0.0, 1.5), 4.0 + i, Color::BLACK.alpha(dark));
    }
}
/// The size of the letters in a box of text, 1 being the usual one.
fn zoom_text(h: HWND, by: f32) {
    unsafe {
        SendMessageW(h, EM_SETZOOM, Some(WPARAM((by * 100.0).round() as usize)), Some(LPARAM(100)));
    }
}
fn shade(c: Color) -> windows::UI::Color {
    let part = |v: f32| (v * 255.0).round() as u8;
    windows::UI::Color { A: 255, R: part(c.r), G: part(c.g), B: part(c.b) }
}
/// Where the volume is kept. The settings belong to the bar, which would write over them.
fn habits() -> std::path::PathBuf {
    util::data_dir().join("look.json")
}
/// Something behind a picture with holes that neither black nor white disappears on.
fn chequer(p: &mut Painter, to: Rect) {
    let see = p.area();
    let (x0, y0, x1, y1) = (to.x.max(see.x), to.y.max(see.y), to.right().min(see.right()), to.bottom().min(see.bottom()));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let r = rect(x0, y0, x1 - x0, y1 - y0);
    p.fill(r, 0.0, rgb(0xb4b4b8));
    p.clip(r);
    const S: f32 = 12.0;
    for j in (y0 / S) as i32..=(y1 / S) as i32 {
        for i in (x0 / S) as i32..=(x1 / S) as i32 {
            if (i + j) % 2 == 0 {
                p.fill(rect(i as f32 * S, j as f32 * S, S, S), 0.0, rgb(0xa2a2a8));
            }
        }
    }
    p.unclip();
}

fn screen(m: isize) -> util::Monitor {
    let all = util::monitors();
    all.iter().find(|x| x.id == m).or(all.first()).cloned().unwrap_or(util::Monitor { id: 0, name: String::new(), x: 0, y: 0, w: 1280, h: 720, scale: 1.0, primary: true })
}
/// The screen of a window. The desktop is on all of them, so there it is the one with the pointer.
fn place_of(owner: isize) -> util::Monitor {
    let desktop = look::is_explorer(owner) && unsafe { GetWindowLongPtrW(hwnd(owner), GWL_STYLE) } as u32 & WS_CAPTION.0 != WS_CAPTION.0;
    if owner == 0 || desktop {
        let (x, y) = util::cursor();
        return screen(util::monitor_at(x, y));
    }
    screen(unsafe { MonitorFromWindow(hwnd(owner), MONITOR_DEFAULTTONEAREST) }.0 as isize)
}
/// The colours and the language of the settings.
fn look_of(cfg: &Config) -> Palette {
    let sys = util::system_look();
    i18n::set_language(i18n::resolve(&cfg.general.language, sys.language));
    let dark = match cfg.look.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => sys.dark,
    };
    // The colour of the wallpaper is known only to the bar, so here that of Windows stands in for it.
    let accent = Color::parse(&cfg.look.accent).or(sys.accent.map(|c| readable(rgb(c)))).unwrap_or(rgb(0x7aa2f7));
    Palette::new(dark, accent, cfg.look.tint)
}
