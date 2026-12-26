//! The window that shows what is in a file: `smooth --look <file>`. It never takes the keyboard by itself, so the arrow
//! keys go on choosing files in the window it was opened from, and it shows whichever is chosen there.
//!
//! Slow work happens on other threads; each answer carries the number of the question, and late ones are dropped.
use crate::deck;
use crate::ui::g;
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{readable, rgb, Color, Palette};
use smooth_core::config::{Config, FileManager, Lang, Theme};
use smooth_core::date::Date;
use smooth_core::i18n::{self, long_date, plural, tr, Tongue};
use smooth_core::look::{clock, decode, extension, file_name, fit, is_text, kind, room, same, svg_size, Ask, Kind, Zoom};
use smooth_core::markdown;
use smooth_core::slides::{self, Deck};
use smooth_core::table::{self, Table};
use smooth_core::zip::Zip;
use smooth_core::{rect, Rect};
use smooth_platform::image::Pixels;
use smooth_platform::look::{self, Facts, Guest, Item, Pdf};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{apps, image};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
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
use windows::Win32::UI::Controls::{SetWindowTheme, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub const FLAG: &str = "--look";
const CLASS: PCWSTR = w!("SmoothLook");
/// The name of a window that is closed, but has not let go of everything yet. No file is called that.
const LEAVING: &str = "|";
/// The strip with the name, the one with the progress of a song, and the line around everything that resizes.
const HEAD: f32 = 52.0;
const FOOT: f32 = 48.0;
const EDGE: f32 = 6.0;
const BUTTON: f32 = 36.0;
const ROW: f32 = 30.0;
const GAP: f32 = 12.0;
/// More of a text, a list or a picture nobody needs to see at a glance.
const TEXT: usize = 2 << 20;
/// A table takes less room on the screen than its text, and is sorted as a whole.
const CELLS: usize = 16 << 20;
/// Presentations beyond this are left to others.
const DECK: usize = 400 << 20;
/// The strip with all slides, and one of them in it.
const STRIP: f32 = 156.0;
const SMALL: f32 = 128.0;
const ROWS: usize = 2000;
const PIXELS: u32 = 3840;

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
        VIEWER.set(Some(v));
        with(|v| v.show(path));
        drain();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            // Keys work wherever the keyboard is in here, also in the box with the text.
            let ours = m.hwnd == hwnd(h) || IsChild(hwnd(h), m.hwnd).as_bool();
            if m.message == WM_KEYDOWN && ours && wanted(m.wParam.0 as u16) {
                push(Ev::Key(m.wParam.0 as u16));
                continue;
            }
            // The box with the text scrolls only while it has the keyboard, so it is done for it.
            if m.message == WM_MOUSEWHEEL && ours && m.hwnd != hwnd(h) && with(|v| matches!(v.view, View::Text(_))) == Some(true) {
                push(Ev::Wheel((m.wParam.0 >> 16) as i16 as i32, 0, 0, false));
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
fn wanted(k: u16) -> bool {
    let k = VIRTUAL_KEY(k);
    let held = [VK_CONTROL, VK_SHIFT, VK_MENU].iter().any(|k| unsafe { GetKeyState(k.0 as i32) } < 0);
    k == VK_ESCAPE || !held && matches!(k, VK_SPACE | VK_RETURN | VK_BACK | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END)
}

// What happens to the window. It is written down first and dealt with one at a time, as many calls to Windows come
// back with the next message before they are done.

enum Ev {
    Size,
    /// The user drags its edge.
    Own,
    Dpi,
    Move(i32, i32),
    Leave,
    Press(i32, i32),
    Release,
    /// How far, where, and whether it goes to the side.
    Wheel(i32, i32, i32, bool),
    Key(u16),
    Ask(Ask, isize),
    News,
    Tick(usize),
    Close,
}

thread_local! {
    static VIEWER: RefCell<Option<Viewer>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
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
                push(Ev::Wheel(if aside { -by } else { by }, p.x, p.y, aside || w.0 & 4 != 0));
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
        _ if (r.right - x) as f32 <= (BUTTON * 5.0 + GAP) * s => HTCLIENT,
        _ => HTCAPTION,
    }
}

// What comes from other threads.

enum News {
    Got(u64, Box<Answer>),
    Page(u64, usize, Option<Pixels>),
    /// The pictures of a slide.
    Slide(u64, usize, Vec<(String, Pixels)>),
    /// Another window is in front.
    Front(isize),
    /// Something else was selected in the window this belongs to.
    Selected(String),
    Opened(u64),
    Failed(u64),
}
struct Answer {
    facts: Option<Facts>,
    icon: Option<Pixels>,
    got: Got,
}
enum Got {
    /// With the size it really has.
    Picture(Pixels, (u32, u32)),
    Drawing(Vec<u8>, (f32, f32)),
    Pages(Pdf),
    List(Vec<Item>, usize),
    Media(MediaSource, bool, Option<Pixels>),
    /// The text, and whether there is more.
    Text(String, bool),
    /// The same with headings and tables, as the box for text wants it.
    Rich(String, bool),
    Table(Table, bool),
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
fn load(path: &str, pal: &Palette) -> Answer {
    let facts = look::facts(path);
    let icon = facts.as_ref().and_then(|_| apps::icon(path, 48));
    let got = match &facts {
        None => Got::Card(None, tr("It cannot be opened")),
        // Looking would bring all of it here.
        Some(f) if f.online => Got::Card(apps::preview(path, 256), tr("Only online: open it to download it")),
        Some(f) => read(path, f, pal).unwrap_or_else(|| Got::Card(apps::preview(path, 512), "")),
    };
    Answer { facts, icon, got }
}
fn read(path: &str, f: &Facts, pal: &Palette) -> Option<Got> {
    let head = if f.folder { vec![] } else { look::head(path, 8192).ok()? };
    let guest = || look::handler(path).map(Got::Guest);
    let list = |r: Option<(Vec<Item>, usize)>| r.map(|(v, n)| Got::List(v, n));
    let words = || {
        let b = look::head(path, TEXT).ok()?;
        Some(Got::Text(decode(&b), f.size > b.len() as u64))
    };
    match kind(path, f.folder, &head) {
        Kind::Folder => list(look::folder(path, ROWS).ok()),
        Kind::Picture => image::upright(path, PIXELS).ok().map(|(p, s)| Got::Picture(p, s)),
        Kind::Vector => {
            let b = look::head(path, 20 << 20).ok()?;
            let size = svg_size(&decode(&b)).unwrap_or((512.0, 512.0));
            Some(Got::Drawing(b, size))
        }
        Kind::Pdf => Pdf::open(path).ok().map(Got::Pages).or_else(guest),
        k @ (Kind::Video | Kind::Sound) => Some(Got::Media(look::media(path).ok()?, k == Kind::Video, apps::preview(path, 512))),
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
            let on = |c: Color| pal.solid.mix(c.alpha(1.0), c.a);
            let c = markdown::Colors { text: on(pal.text), dim: on(pal.dim), accent: pal.accent, well: on(pal.track), line: on(pal.track) };
            Some(Got::Rich(markdown::rtf(&decode(&b), &c), f.size > b.len() as u64))
        }
        Kind::Text => words(),
        Kind::Other => guest().or_else(|| is_text(&head).then(words)?),
    }
}

/// What the window has inside.
enum View {
    Wait,
    Picture {
        b: Rc<Bitmap>,
        size: (f32, f32),
        zoom: Zoom,
        clear: bool,
    },
    Pages {
        pdf: Arc<Pdf>,
        ready: HashMap<usize, Rc<Bitmap>>,
        asked: HashSet<usize>,
        wide: u32,
        at: f32,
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
    Card(Option<Rc<Bitmap>>, &'static str),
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
        let _ = self.player.Close();
    }
}
impl Drop for View {
    fn drop(&mut self) {
        if let View::Guest(g, _) = self {
            // It has to go before its window does.
            g.take();
        }
        if let View::Text(h) | View::Guest(_, h) = self {
            unsafe {
                let _ = DestroyWindow(*h);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Before,
    After,
    Open,
    Reveal,
    Close,
    Play,
    Seek,
    Body,
}

const LATE: usize = 1;
const SECOND: usize = 2;

struct Viewer {
    window: isize,
    owner: Arc<AtomicIsize>,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    back: SpriteVisual,
    head: Layer,
    body: Layer,
    foot: Layer,
    pal: Palette,
    scale: f32,
    path: String,
    facts: Option<Facts>,
    icon: Option<Rc<Bitmap>>,
    /// More to say about it, next to its size.
    more: String,
    view: View,
    turn: u64,
    wire: Wire,
    rx: Receiver<News>,
    out: bool,
    /// The user has given it a size, which it keeps.
    own: bool,
    hover: Option<Spot>,
    grab: Option<(Spot, i32, i32)>,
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
            let pal = look_of(&cfg);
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
            let back = c.CreateSpriteVisual()?;
            let s = pal.solid;
            let part = |v: f32| (v * 255.0).round() as u8;
            back.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: part(s.r), G: part(s.g), B: part(s.b) })?)?;
            let (head, body, foot) = (gfx.layer()?, gfx.layer()?, gfx.layer()?);
            let all = root.Children()?;
            all.InsertAtTop(&back)?;
            for l in [&body, &foot, &head] {
                all.InsertAtTop(&l.visual)?;
            }
            let (tx, rx) = channel();
            let v = Viewer {
                window: id(h),
                owner: Arc::new(owner.into()),
                _target: target,
                root,
                back,
                head,
                body,
                foot,
                gfx,
                pal,
                scale: at.scale,
                path: String::new(),
                facts: None,
                icon: None,
                more: String::new(),
                view: View::Wait,
                turn: 0,
                wire: Wire { tx, window: id(h) },
                rx,
                out: false,
                own: false,
                hover: None,
                grab: None,
                turned: 0.0,
                files: cfg.bar.files.clone(),
            };
            SCALE.set(v.scale);
            v.follow();
            Ok(v)
        }
    }
    /// Look at the window this belongs to, five times a second while there is something to see.
    fn follow(&self) {
        let (owner, wire) = (self.owner.clone(), self.wire.clone());
        look::thread("follow", move || {
            let (mut front, mut last) = (look::front(), None);
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let (o, f) = (owner.load(Relaxed), look::front());
                if f != front && f != 0 {
                    front = f;
                    if !wire.send(News::Front(f)) {
                        return;
                    }
                }
                if f == o && look::is_explorer(o) && look::in_files() {
                    let now = look::selected(o);
                    // The first look only finds out where things stand.
                    if let (Some(p), Some(Some(l))) = (&now, &last) {
                        if p != l && !wire.send(News::Selected(p.clone())) {
                            return;
                        }
                    }
                    if now.is_some() || last.is_none() {
                        last = Some(now);
                    }
                }
            }
        });
    }

    // What to show.

    fn show(&mut self, path: String) {
        self.turn += 1;
        SHOWN.set(path.clone());
        self.path = path.clone();
        let (turn, wire, pal) = (self.turn, self.wire.clone(), self.pal);
        look::thread("load", move || {
            wire.send(News::Got(turn, Box::new(load(&path, &pal))));
        });
        if !self.out {
            unsafe { SetTimer(Some(hwnd(self.window)), LATE, 250, None) };
        }
    }
    fn news(&mut self, n: News) {
        match n {
            News::Got(t, a) if t == self.turn => self.got(*a),
            News::Page(t, i, p) if t == self.turn => {
                if let (View::Pages { ready, asked, .. }, Some(p)) = (&mut self.view, p) {
                    asked.remove(&i);
                    ready.insert(i, bitmap(p));
                    self.paint_body();
                }
            }
            News::Slide(t, i, p) if t == self.turn => self.slide(i, p),
            News::Opened(t) if t == self.turn => {
                let size = match &self.view {
                    View::Media(m) if m.film.is_some() => m.player.PlaybackSession().and_then(|s| Ok((s.NaturalVideoWidth()?, s.NaturalVideoHeight()?))).ok(),
                    _ => None,
                };
                if let Some((w, h)) = size.filter(|s| s.0 > 0 && s.1 > 0) {
                    self.more = format!("{w} × {h}");
                    self.resize(w as f32 / self.scale, h as f32 / self.scale + FOOT);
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
                self.resize(480.0, 320.0);
                self.paint();
            }
            News::Front(f) => self.layer(f),
            News::Selected(p) if !same(&p, &self.path) => self.show(p),
            _ => {}
        }
    }
    /// Above the window it belongs to, but not above whatever else is in front.
    fn layer(&self, front: isize) {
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
    }
    fn got(&mut self, a: Answer) {
        self.facts = a.facts;
        self.icon = a.icon.map(bitmap);
        self.more.clear();
        let s = self.scale;
        // What was there goes first: a film goes on talking, and a window would stay on top.
        self.set(View::Wait);
        let (w, h) = match a.got {
            Got::Picture(p, (w, h)) => {
                self.more = format!("{w} × {h}");
                let clear = p.bgra.as_chunks::<4>().0.iter().any(|q| q[3] < 255);
                let size = (w as f32 / s, h as f32 / s);
                self.view = View::Picture { b: bitmap(p), size, zoom: Zoom::default(), clear };
                size
            }
            Got::Drawing(b, size) => {
                // Large enough to fill the window, and to be looked at more closely.
                let k = (2400.0 / size.0.max(size.1)).clamp(0.1, 64.0);
                self.view = match self.gfx.svg(&b, size, k) {
                    Ok((w, h, px)) => View::Picture { b: Bitmap::new(w, h, px), size: (1e4, 1e4 * size.1 / size.0), zoom: Zoom::default(), clear: true },
                    Err(_) => View::Card(None, ""),
                };
                let k = (640.0 / size.0.max(size.1)).max(1.0);
                (size.0 * k, size.1 * k)
            }
            Got::Pages(pdf) => {
                self.more = plural(pdf.pages as u64, "page", "pages", ["strona", "strony", "stron"]);
                let (w, h) = pdf.sizes.first().copied().unwrap_or((800.0, 1100.0));
                let wide = 860f32.max(w.min(1200.0));
                self.view = View::Pages { pdf: Arc::new(pdf), ready: HashMap::new(), asked: HashSet::new(), wide: 0, at: 0.0 };
                (wide, wide * h / w + 2.0 * GAP)
            }
            Got::List(items, all) => {
                self.more = plural(all as u64, "item", "items", ["element", "elementy", "elementów"]);
                let h = items.len().clamp(4, 18) as f32 * ROW + 2.0 * GAP;
                let folder = self.facts.as_ref().is_some_and(|f| f.folder);
                self.view = View::List { items, all, at: 0.0, folder, chosen: None };
                (600.0, h)
            }
            Got::Text(t, cut) => {
                if cut {
                    self.more = tr("only the beginning").into();
                }
                let prose = matches!(extension(&self.path).as_str(), "txt" | "log" | "srt" | "vtt" | "rst" | "tex");
                self.view = self.text_box(&t, prose, false).map_or(View::Card(None, ""), View::Text);
                (920.0, 700.0)
            }
            Got::Rich(t, cut) => {
                if cut {
                    self.more = tr("only the beginning").into();
                }
                self.view = self.text_box(&t, true, true).map_or(View::Card(None, ""), View::Text);
                (860.0, 860.0)
            }
            Got::Table(t, cut) => {
                self.more = plural(t.rows.len() as u64, "row", "rows", ["wiersz", "wiersze", "wierszy"]) + ", " + &plural(t.head.len() as u64, "column", "columns", ["kolumna", "kolumny", "kolumn"]);
                if cut {
                    self.more += &format!(" ({})", tr("only the beginning"));
                }
                let wide: Vec<f32> = (0..t.head.len()).map(|i| self.column(&t, i)).collect();
                let size = (wide.iter().sum::<f32>() + 2.0 * GAP, (t.rows.len().clamp(5, 24) + 1) as f32 * ROW + 2.0 * GAP);
                self.view = View::Table { t, wide, at: (0.0, 0.0), by: None };
                (size.0.clamp(560.0, 1280.0), size.1)
            }
            Got::Deck(deck, file) => {
                let ((w, h), many) = (deck.size, deck.slides.len() > 1);
                let show = Show { deck: Arc::new(deck), file: Arc::new(file), at: 0, strip: 0.0, small: HashMap::new(), large: HashMap::new(), wide: 0, asked: HashSet::new() };
                self.view = View::Deck(Box::new(show));
                self.count();
                let wide = if h > w { 560.0 } else { 960.0 };
                (wide + 2.0 * GAP + if many { STRIP } else { 0.0 }, wide * h / w + 2.0 * GAP)
            }
            Got::Media(f, film, art) => match self.play(&f, film) {
                Ok((player, film)) => {
                    let size = if film.is_some() { (960.0, 540.0 + FOOT) } else { (480.0, 300.0 + FOOT) };
                    self.view = View::Media(Media { player, film, art: art.map(bitmap) });
                    unsafe { SetTimer(Some(hwnd(self.window)), SECOND, 250, None) };
                    size
                }
                Err(_) => {
                    self.view = View::Card(art.map(bitmap), tr("Windows cannot play this format"));
                    (480.0, 320.0)
                }
            },
            Got::Guest(who) => {
                // The window comes first; the preview may take a while.
                self.resize(980.0, 740.0);
                self.paint();
                self.appear();
                self.view = self.guest(&who);
                (980.0, 740.0)
            }
            Got::Card(p, why) => {
                self.view = View::Card(p.map(bitmap), why);
                (480.0, 320.0)
            }
        };
        self.resize(w, h);
        self.paint();
        self.appear();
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
    /// Which slide of how many.
    fn count(&mut self) {
        if let View::Deck(s) = &self.view {
            self.more = format!("{} {} / {}", tr("Slide"), s.at + 1, s.deck.all);
        }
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
            send(EM_SETBKGNDCOLOR, 0, colour(self.pal.solid).0 as isize);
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
                return Ok(h);
            }
            // For what comes, and for all of it.
            send(EM_SETCHARFORMAT, 0, &f as *const _ as isize);
            SetWindowTextW(h, &HSTRING::from(t))?;
            send(EM_SETCHARFORMAT, 4, &f as *const _ as isize);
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
    fn play(&self, f: &MediaSource, film: bool) -> Result<(MediaPlayer, Option<(SpriteVisual, MediaPlayerSurface)>)> {
        let p = MediaPlayer::new()?;
        // Nothing for the media keys and for the pill: it is only a look.
        p.CommandManager()?.SetIsEnabled(false)?;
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
    fn area(&self) -> Rect {
        let (w, h) = self.size();
        let foot = if matches!(self.view, View::Media(_)) { FOOT } else { 0.0 };
        rect(0.0, HEAD, w, (h - HEAD - foot).max(1.0))
    }
    /// Room for a window in this one, which leaves the edges free to be dragged.
    fn inside(&self) -> Rect {
        let a = self.area();
        // Something to read has a margin.
        let left = if matches!(self.view, View::Text(_)) && extension(&self.path).starts_with('m') { 28.0 } else { GAP };
        rect(left, a.y, (a.w - left - EDGE).max(1.0), (a.h - EDGE).max(1.0))
    }
    fn put(&self, h: HWND, a: Rect) {
        unsafe {
            let _ = SetWindowPos(h, None, self.px(a.x), self.px(a.y), self.px(a.w), self.px(a.h), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    /// Give the window room for so much content, around the place where it is.
    fn resize(&mut self, w: f32, h: f32) {
        if self.own {
            return;
        }
        unsafe {
            let me = hwnd(self.window);
            let at = if self.out { screen(id(HWND(MonitorFromWindow(me, MONITOR_DEFAULTTONEAREST).0))) } else { place_of(self.owner.load(Relaxed)) };
            let mut r = RECT::default();
            let _ = GetWindowRect(me, &mut r);
            let (cx, cy) = if self.out { ((r.left + r.right) / 2, (r.top + r.bottom) / 2) } else { (at.x + at.w / 2, at.y + at.h / 2) };
            let free = (at.w as f32 / self.scale, at.h as f32 / self.scale);
            // Pictures, films and slides keep their shape.
            let shaped = matches!(self.view, View::Picture { .. } | View::Media(_) | View::Deck(_));
            let (w, h) = if shaped { fit(w, h, HEAD, free) } else { room(w, h, HEAD, free) };
            let (w, h) = (self.px(w), self.px(h));
            let x = (cx - w / 2).clamp(at.x, (at.x + at.w - w).max(at.x));
            let y = (cy - h / 2).clamp(at.y, (at.y + at.h - h).max(at.y));
            let _ = SetWindowPos(me, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    fn button(&self, i: usize) -> Rect {
        let w = self.size().0;
        rect(w - GAP / 2.0 - BUTTON * (5 - i) as f32, (HEAD - BUTTON) / 2.0, BUTTON, BUTTON)
    }
    fn bar(&self) -> Rect {
        let (w, h) = self.size();
        rect(64.0, h - FOOT, (w - 64.0 - 118.0).max(1.0), FOOT)
    }
    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        for (i, s) in [Spot::Before, Spot::After, Spot::Open, Spot::Reveal, Spot::Close].into_iter().enumerate() {
            if self.button(i).contains(x, y) {
                return Some(s);
            }
        }
        if matches!(self.view, View::Media(_)) && y > self.area().bottom() {
            return if self.bar().contains(x, y) { Some(Spot::Seek) } else { (x < 60.0).then_some(Spot::Play) };
        }
        self.area().contains(x, y).then_some(Spot::Body)
    }

    // What happens.

    fn event(&mut self, e: Ev) {
        let s = self.scale;
        match e {
            Ev::Size => self.paint(),
            Ev::Own => self.own = true,
            Ev::Dpi => {
                self.scale = unsafe { GetDpiForWindow(hwnd(self.window)) }.max(96) as f32 / 96.0;
                SCALE.set(self.scale);
                self.paint();
            }
            Ev::Move(x, y) => {
                if let Some((g, px, py)) = self.grab {
                    let (dx, dy) = ((x - px) as f32 / s, (y - py) as f32 / s);
                    match g {
                        Spot::Seek => self.seek(x as f32 / s),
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
                match at {
                    Spot::Before => self.step(-1),
                    Spot::After => self.step(1),
                    Spot::Open => self.open(),
                    Spot::Reveal => {
                        crate::files::reveal(&self.path, self.files.as_ref());
                        self.close();
                    }
                    Spot::Close => self.close(),
                    Spot::Play => self.pause(),
                    Spot::Seek => self.seek(x1),
                    Spot::Body if matches!(self.view, View::Media(_)) => self.pause(),
                    Spot::Body => self.press(x1, y1),
                }
            }
            Ev::Release => self.grab = None,
            Ev::Wheel(by, x, y, aside) => self.wheel(by as f32 / 120.0, x as f32 / s, y as f32 / s, aside),
            Ev::Key(k) => match VIRTUAL_KEY(k) {
                VK_RETURN => self.enter(),
                VK_LEFT => self.step(-1),
                VK_RIGHT => self.step(1),
                VK_BACK => {
                    if let Some(p) = std::path::Path::new(&self.path).parent().map(|p| p.to_string_lossy().into_owned()) {
                        self.show(p);
                    }
                }
                VK_ESCAPE | VK_SPACE => self.close(),
                VK_UP => self.up_down(-1),
                VK_DOWN => self.up_down(1),
                VK_PRIOR => self.scroll(-self.area().h * 0.9),
                VK_NEXT => self.scroll(self.area().h * 0.9),
                VK_HOME => self.scroll(-1e9),
                VK_END => self.scroll(1e9),
                _ => {}
            },
            Ev::Ask(Ask::Focus, _) => self.take_keys(),
            Ev::Ask(Ask::Close, _) | Ev::Close => self.close(),
            Ev::Ask(Ask::Toggle(p), _) if same(&p, &self.path) => self.close(),
            Ev::Ask(Ask::Toggle(p) | Ask::Switch(p), owner) => {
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
                // Better an empty window than none at all.
                self.resize(600.0, 400.0);
                self.paint();
                self.appear();
            }
            Ev::Tick(_) => self.paint_foot(),
        }
    }
    fn close(&mut self) {
        // At once; what takes time to let go comes after.
        unsafe {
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
    fn point(&mut self, at: Option<Spot>) {
        if at != self.hover {
            self.hover = at;
            self.paint_head();
            self.paint_foot();
        }
    }
    fn pause(&mut self) {
        if let View::Media(m) = &self.view {
            let (at, all) = m.time();
            if all > 0.0 && at >= all - 0.05 {
                self.seek_to(0.0);
            }
            if let View::Media(m) = &self.view {
                let _ = if m.playing() { m.player.Pause() } else { m.player.Play() };
            }
            self.paint_foot();
        }
    }
    fn seek(&mut self, x: f32) {
        let b = self.bar();
        self.seek_to(((x - b.x) / b.w).clamp(0.0, 1.0));
        self.paint_foot();
    }
    fn seek_to(&self, part: f32) {
        if let View::Media(m) = &self.view {
            let t = TimeSpan { Duration: (m.time().1 * part as f64 * 1e7) as i64 };
            let _ = m.player.PlaybackSession().and_then(|s| s.SetPosition(t));
        }
    }
    /// Show the next file, or the one before: in the order of Explorer if it is shown there, else by name.
    fn step(&self, by: i32) {
        let (owner, path, wire) = (self.owner.load(Relaxed), self.path.clone(), self.wire.clone());
        look::thread("step", move || {
            let there = if look::is_explorer(owner) { look::step(owner, &path, by) } else { None };
            if let Some(p) = there.unwrap_or_else(|| look::neighbour(&path, by)) {
                wire.send(News::Selected(p));
            }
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
            View::Pages { .. } | View::List { .. } | View::Table { .. } | View::Deck(_) | View::Text(_) => self.scroll(by as f32 * 60.0),
            // Nothing to move in here, so they do what they do in a list of files.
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
            View::Deck(s) => {
                let i = s.at + 1;
                self.go(i);
            }
            _ => {}
        }
    }
    /// Show this slide.
    fn go(&mut self, i: usize) {
        let h = self.area().h;
        let View::Deck(s) = &mut self.view else { return };
        s.at = i.min(s.deck.slides.len().saturating_sub(1));
        // Its small picture comes into view, with those around it.
        let (y, tall) = (s.at as f32 * s.tall(), s.tall());
        s.strip = s.strip.min(y - tall).max(y + 2.0 * tall + GAP - h);
        s.settle(h);
        self.count();
        self.paint_head();
        self.paint_body();
    }
    fn wheel(&mut self, by: f32, x: f32, y: f32, aside: bool) {
        let a = self.area();
        match &mut self.view {
            View::Picture { b, size, zoom, .. } => {
                let shown = shown(b, *size, a);
                *zoom = zoom.at(1.25f32.powf(by), (x - a.cx(), y - a.cy())).moved(0.0, 0.0, shown, (a.w, a.h));
                self.paint_body();
            }
            View::Deck(s) if x >= strip(&s.deck) => {
                self.turned -= by;
                let n = self.turned.trunc();
                self.turned -= n;
                if n != 0.0 {
                    let to = (s.at as f32 + n).max(0.0) as usize;
                    self.go(to);
                }
            }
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
        let a = self.area();
        match &mut self.view {
            View::Picture { b, size, zoom, .. } => {
                let shown = shown(b, *size, a);
                *zoom = zoom.moved(dx, dy, shown, (a.w, a.h));
                self.paint_body();
            }
            View::Table { .. } => self.slide_table(dx, dy),
            _ => {}
        }
    }
    fn scroll(&mut self, by: f32) {
        let a = self.area();
        let tall = match &mut self.view {
            View::Pages { pdf, .. } => pages(pdf, a.w).last().map_or(0.0, |r| r.bottom() + GAP),
            View::List { items, .. } => items.len() as f32 * ROW + 2.0 * GAP,
            View::Table { .. } => return self.slide_table(0.0, -by),
            View::Deck(s) => {
                s.settle(a.h);
                let to = match by {
                    b if b <= -1e9 => 0,
                    b if b >= 1e9 => usize::MAX,
                    b if b < 0.0 => s.at.saturating_sub(1),
                    b if b > 0.0 => s.at + 1,
                    _ => return,
                };
                return self.go(to);
            }
            View::Text(h) => {
                let how = match by {
                    b if b <= -1e9 => SB_TOP,
                    b if b >= 1e9 => SB_BOTTOM,
                    b if b < -90.0 => SB_PAGEUP,
                    b if b > 90.0 => SB_PAGEDOWN,
                    b if b < 0.0 => SB_LINEUP,
                    b if b > 0.0 => SB_LINEDOWN,
                    _ => return,
                };
                unsafe { SendMessageW(*h, WM_VSCROLL, Some(WPARAM(how.0 as usize)), Some(LPARAM(0))) };
                return;
            }
            _ => return,
        };
        if let View::Pages { at, .. } | View::List { at, .. } = &mut self.view {
            *at = (*at + by).clamp(0.0, (tall - a.h).max(0.0));
        }
        self.paint_body();
    }

    // Painting.

    fn paint(&mut self) {
        let (w, h) = self.size();
        let _ = self.back.SetSize(Vector2 { X: w * self.scale, Y: h * self.scale });
        self.paint_head();
        self.scroll(0.0);
        self.paint_body();
        self.paint_foot();
        let a = self.area();
        let i = self.inside();
        match &self.view {
            View::Text(h) => self.put(*h, i),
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
    fn paint_head(&self) {
        let c = self.pal;
        let line = |size, weight, color| TextStyle { size, weight, align: Align::Left, color, wrap: false };
        self.layer_at(&self.head, rect(0.0, 0.0, self.size().0, HEAD), |p| {
            let mut a = p.area().inset(14.0, 0.0);
            a.cut_right(BUTTON * 5.0);
            let i = a.cut_left(26.0).center(26.0, 26.0);
            match &self.icon {
                Some(b) => p.image_fit(b, i, 1.0),
                None => p.icon(g::FILE, i, 18.0, c.dim),
            }
            a.cut_left(10.0);
            p.text(file_name(&self.path), rect(a.x, 8.0, a.w, 20.0), line(13.5, 600, c.text));
            p.text(&self.about(), rect(a.x, 27.0, a.w, 16.0), line(11.5, 400, c.dim));
            for (n, (s, gl)) in [(Spot::Before, g::LEFT), (Spot::After, g::RIGHT), (Spot::Open, g::WINDOW), (Spot::Reveal, g::FOLDER), (Spot::Close, g::CLOSE)].into_iter().enumerate() {
                let r = self.button(n);
                if self.hover == Some(s) {
                    p.fill(r.inset(2.0, 2.0), 9.0, c.track);
                }
                p.icon(gl, r, 14.0, if self.hover == Some(s) { c.text } else { c.dim });
            }
        });
    }
    /// What it is, how large, from when.
    fn about(&self) -> String {
        let Some(f) = &self.facts else { return String::new() };
        let size = if f.folder { String::new() } else { bytes(f.size) };
        let day = f.changed.map(|t| Date::from_days(t.div_euclid(86400))).map(|d| format!("{} {}", long_date(d), d.y)).unwrap_or_default();
        [&f.sort, &self.more, &size, &day].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  ·  ")
    }
    fn paint_foot(&self) {
        let (View::Media(m), (w, h)) = (&self.view, self.size()) else {
            let _ = self.foot.visual.SetIsVisible(false);
            return;
        };
        let _ = self.foot.visual.SetIsVisible(true);
        let (c, (at, all)) = (self.pal, m.time());
        self.layer_at(&self.foot, rect(0.0, h - FOOT, w, FOOT), |p| {
            let b = rect(14.0, (FOOT - BUTTON) / 2.0, BUTTON, BUTTON);
            p.fill(b, BUTTON / 2.0, if self.hover == Some(Spot::Play) { c.track } else { c.card });
            p.icon(if m.playing() { g::PAUSE } else { g::PLAY }, b, 14.0, c.text);
            let r = self.bar();
            let t = rect(r.x, FOOT / 2.0 - 2.5, r.w, 5.0);
            p.fill(t, 2.5, c.track);
            let part = if all > 0.0 { (at / all) as f32 } else { 0.0 };
            p.fill(rect(t.x, t.y, t.w * part, t.h), 2.5, c.accent);
            p.circle(t.x + t.w * part, t.cy(), if self.hover == Some(Spot::Seek) { 7.0 } else { 5.0 }, c.accent);
            let s = format!("{} / {}", clock(at as i64), clock(all as i64));
            p.text(&s, rect(r.right() + 8.0, 0.0, w - r.right() - 22.0, FOOT), TextStyle { size: 11.5, weight: 400, align: Align::Right, color: c.dim, wrap: false });
        });
    }
    fn paint_body(&mut self) {
        let (a, c, scale) = (self.area(), self.pal, self.scale);
        let (turn, wire) = (self.turn, self.wire.clone());
        if let View::Pages { pdf, ready, asked, wide, at } = &mut self.view {
            let all = pages(pdf, a.w);
            let w = (all.first().map_or(1.0, |r| r.w) * scale).round() as u32;
            if *wide != w {
                // The old ones stay until the sharp ones come.
                *wide = w;
                asked.clear();
                ready.retain(|i, _| all.get(*i).is_some_and(|r| r.bottom() > *at && r.y < *at + a.h));
            }
            // Those in view, and the one after.
            let near: Vec<usize> = (0..all.len()).filter(|i| all[*i].bottom() > *at - a.h * 0.3 && all[*i].y < *at + a.h * 1.6).collect();
            ready.retain(|i, _| near.contains(i));
            let missing: Vec<(usize, u32)> =
                near.iter().map(|i| (*i, (all[*i].w * scale).round() as u32)).filter(|(i, w)| ready.get(i).is_none_or(|b| b.w.abs_diff(*w) > 2) && asked.insert(*i)).collect();
            if !missing.is_empty() {
                let (pdf, wire) = (pdf.clone(), wire.clone());
                look::thread("pages", move || {
                    for (i, w) in missing {
                        if !wire.send(News::Page(turn, i, pdf.page(i, w).ok())) {
                            return;
                        }
                    }
                });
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
        let center = |size, weight, color| TextStyle { size, weight, align: Align::Center, color, wrap: false };
        self.layer_at(&self.body, a, |p| {
            let r = p.area();
            match &self.view {
                View::Wait => p.text(tr("Loading…"), r, center(13.0, 400, c.faint)),
                View::Picture { b, size, zoom, clear } => {
                    let (w, h) = shown(b, *size, a);
                    let to = r.center(w * zoom.by, h * zoom.by).offset(zoom.x, zoom.y);
                    p.clip(r);
                    if *clear {
                        chequer(p, to);
                    }
                    p.image_fit(b, to, 1.0);
                    p.unclip();
                }
                View::Pages { pdf, ready, at, .. } => {
                    for (i, q) in pages(pdf, r.w).into_iter().enumerate() {
                        let q = q.offset(0.0, -at);
                        if !p.sees(q) {
                            continue;
                        }
                        p.fill(q, 2.0, Color::WHITE);
                        if let Some(b) = ready.get(&i) {
                            p.image_fit(b, q, 1.0);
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
                    // Until it is sharp, the small one does.
                    match s.large.get(&s.at).or(s.small.get(&s.at)) {
                        Some(b) => p.image_part(b, q, [0.0; 4]),
                        None => p.fill(q, 2.0, c.track),
                    }
                }
                View::Media(m) if m.film.is_none() => match &m.art {
                    Some(b) => p.image_fit(b, r.center((r.w - 48.0).min(260.0), (r.h - 32.0).min(260.0)), 1.0),
                    None => p.icon(g::SPEAKER, r, 56.0, c.dim),
                },
                View::Card(b, why) => {
                    let mut r = r.inset(24.0, 16.0);
                    if !why.is_empty() {
                        p.text(why, r.cut_bottom(26.0), center(12.5, 400, c.dim));
                    }
                    match b.as_ref().or(self.icon.as_ref()) {
                        Some(b) => p.image_fit(b, r.center(r.w, r.h.min(256.0)), 1.0),
                        None => p.icon(g::FILE, r, 64.0, c.dim),
                    }
                }
                View::Text(_) | View::Guest(..) | View::Media(_) => {}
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
    let r = rect(left, 0.0, (a.w - left).max(1.0), a.h).inset(GAP, GAP);
    let k = (r.w / d.size.0).min(r.h / d.size.1).max(0.01);
    r.center(d.size.0 * k, d.size.1 * k)
}
/// The places of the pages below each other, all of the width of the first or less.
fn pages(pdf: &Pdf, w: f32) -> Vec<Rect> {
    let room = (w - 2.0 * GAP).max(1.0);
    let widest = pdf.sizes.iter().map(|s| s.0).fold(1.0, f32::max);
    let mut y = 0.0;
    pdf.sizes
        .iter()
        .map(|(pw, ph)| {
            let (w1, h1) = (room * pw / widest, room * ph / widest);
            let r = rect((w - w1) / 2.0, y, w1, h1);
            y += h1 + GAP;
            r
        })
        .collect()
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
    i18n::speak(match cfg.general.language {
        Lang::Auto => sys.tongue,
        Lang::En => Tongue::English,
        Lang::Pl => Tongue::Polish,
        Lang::It => Tongue::Italian,
    });
    let dark = match cfg.look.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => sys.dark,
    };
    // The colour of the wallpaper is known only to the bar, so here that of Windows stands in for it.
    let accent = Color::parse(&cfg.look.accent).or(sys.accent.map(|c| readable(rgb(c)))).unwrap_or(rgb(0x7aa2f7));
    Palette::new(dark, accent, cfg.look.tint)
}
