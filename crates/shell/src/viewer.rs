//! The window that shows what is in a file: `smooth --look <file>`. It never takes the keyboard by itself, so the arrow
//! keys go on choosing files in the window it was opened from, and it shows whichever is chosen there.
//!
//! Slow work happens on other threads; each answer carries the number of the question, and late ones are dropped.
use crate::ui::g;
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{readable, rgb, Color, Palette};
use smooth_core::config::{Config, Lang, Theme};
use smooth_core::date::Date;
use smooth_core::i18n::{self, long_date, plural, tr, Tongue};
use smooth_core::look::{clock, decode, extension, file_name, fit, is_text, kind, same, svg_size, Ask, Kind, Zoom};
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
use windows::Win32::UI::Controls::{SetWindowTheme, WM_MOUSELEAVE};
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
    matches!(VIRTUAL_KEY(k), VK_ESCAPE | VK_SPACE | VK_RETURN) || with(|v| v.scrolls()).unwrap_or(false) && matches!(VIRTUAL_KEY(k), VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END)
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
    Wheel(i32, i32, i32),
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
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(h, &mut p);
                push(Ev::Wheel((w.0 >> 16) as i16 as i32, p.x, p.y));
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
        _ if (r.right - x) as f32 <= (BUTTON * 3.0 + GAP) * s => HTCLIENT,
        _ => HTCAPTION,
    }
}

// What comes from other threads.

enum News {
    Got(u64, Box<Answer>),
    Page(u64, usize, Option<Pixels>),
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
fn load(path: &str) -> Answer {
    let facts = look::facts(path);
    let icon = facts.as_ref().and_then(|_| apps::icon(path, 48));
    let got = match &facts {
        None => Got::Card(None, tr("It cannot be opened")),
        // Looking would bring all of it here.
        Some(f) if f.online => Got::Card(apps::preview(path, 256), tr("Only online: open it to download it")),
        Some(f) => read(path, f).unwrap_or_else(|| Got::Card(apps::preview(path, 512), "")),
    };
    Answer { facts, icon, got }
}
fn read(path: &str, f: &Facts) -> Option<Got> {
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
        Kind::Text => words(),
        Kind::Other => guest().or_else(|| is_text(&head).then(words)?),
    }
}

/// What the window has inside.
enum View {
    Wait,
    Picture { b: Rc<Bitmap>, size: (f32, f32), zoom: Zoom, clear: bool },
    Pages { pdf: Arc<Pdf>, ready: HashMap<usize, Rc<Bitmap>>, asked: HashSet<usize>, wide: u32, at: f32 },
    List { items: Vec<Item>, all: usize, at: f32 },
    Media(Media),
    Text(HWND),
    Guest(Option<Guest>, HWND),
    Card(Option<Rc<Bitmap>>, &'static str),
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
        let (turn, wire) = (self.turn, self.wire.clone());
        look::thread("load", move || {
            wire.send(News::Got(turn, Box::new(load(&path))));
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
                self.view = View::List { items, all, at: 0.0 };
                (600.0, h)
            }
            Got::Text(t, cut) => {
                if cut {
                    self.more = tr("only the beginning").into();
                }
                let prose = matches!(extension(&self.path).as_str(), "txt" | "md" | "markdown" | "log" | "srt" | "vtt" | "rst" | "tex");
                self.view = self.text_box(&t, prose).map_or(View::Card(None, ""), View::Text);
                (920.0, 700.0)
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
    fn text_box(&self, t: &str, prose: bool) -> Result<HWND> {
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
        rect(GAP, a.y, (a.w - GAP - EDGE).max(1.0), (a.h - EDGE).max(1.0))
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
            let (w, h) = fit(w, h, HEAD, (at.w as f32 / self.scale, at.h as f32 / self.scale));
            let (w, h) = (self.px(w), self.px(h));
            let x = (cx - w / 2).clamp(at.x, (at.x + at.w - w).max(at.x));
            let y = (cy - h / 2).clamp(at.y, (at.y + at.h - h).max(at.y));
            let _ = SetWindowPos(me, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    fn button(&self, i: usize) -> Rect {
        let w = self.size().0;
        rect(w - GAP / 2.0 - BUTTON * (3 - i) as f32, (HEAD - BUTTON) / 2.0, BUTTON, BUTTON)
    }
    fn bar(&self) -> Rect {
        let (w, h) = self.size();
        rect(64.0, h - FOOT, (w - 64.0 - 118.0).max(1.0), FOOT)
    }
    fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        for (i, s) in [Spot::Open, Spot::Reveal, Spot::Close].into_iter().enumerate() {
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
                    Spot::Open => self.open(),
                    Spot::Reveal => {
                        util::reveal(&self.path);
                        self.close();
                    }
                    Spot::Close => self.close(),
                    Spot::Play => self.pause(),
                    Spot::Seek => self.seek(x1),
                    Spot::Body if matches!(self.view, View::Media(_)) => self.pause(),
                    Spot::Body => {}
                }
            }
            Ev::Release => self.grab = None,
            Ev::Wheel(by, x, y) => self.wheel(by as f32 / 120.0, x as f32 / s, y as f32 / s),
            Ev::Key(k) => match VIRTUAL_KEY(k) {
                VK_RETURN => self.open(),
                VK_ESCAPE | VK_SPACE => self.close(),
                VK_UP => self.scroll(-60.0),
                VK_DOWN => self.scroll(60.0),
                VK_PRIOR => self.scroll(-self.area().h * 0.9),
                VK_NEXT => self.scroll(self.area().h * 0.9),
                VK_HOME => self.scroll(-1e9),
                VK_END => self.scroll(1e9),
                _ => {}
            },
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
        util::open(&self.path);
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
    fn wheel(&mut self, by: f32, x: f32, y: f32) {
        let a = self.area();
        if let View::Picture { b, size, zoom, .. } = &mut self.view {
            let shown = shown(b, *size, a);
            *zoom = zoom.at(1.25f32.powf(by), (x - a.cx(), y - a.cy())).moved(0.0, 0.0, shown, (a.w, a.h));
            self.paint_body();
        } else {
            self.scroll(-by * 90.0);
        }
    }
    fn drag(&mut self, dx: f32, dy: f32) {
        let a = self.area();
        if let View::Picture { b, size, zoom, .. } = &mut self.view {
            let shown = shown(b, *size, a);
            *zoom = zoom.moved(dx, dy, shown, (a.w, a.h));
            self.paint_body();
        }
    }
    fn scrolls(&self) -> bool {
        matches!(self.view, View::Pages { .. } | View::List { .. })
    }
    fn scroll(&mut self, by: f32) {
        let a = self.area();
        let tall = match &self.view {
            View::Pages { pdf, .. } => pages(pdf, a.w).last().map_or(0.0, |r| r.bottom() + GAP),
            View::List { items, .. } => items.len() as f32 * ROW + 2.0 * GAP,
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
            a.cut_right(BUTTON * 3.0);
            let i = a.cut_left(26.0).center(26.0, 26.0);
            match &self.icon {
                Some(b) => p.image_fit(b, i, 1.0),
                None => p.icon(g::FILE, i, 18.0, c.dim),
            }
            a.cut_left(10.0);
            p.text(file_name(&self.path), rect(a.x, 8.0, a.w, 20.0), line(13.5, 600, c.text));
            p.text(&self.about(), rect(a.x, 27.0, a.w, 16.0), line(11.5, 400, c.dim));
            for (n, (s, gl)) in [(Spot::Open, g::WINDOW), (Spot::Reveal, g::FOLDER), (Spot::Close, g::CLOSE)].into_iter().enumerate() {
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
                let pdf = pdf.clone();
                look::thread("pages", move || {
                    for (i, w) in missing {
                        if !wire.send(News::Page(turn, i, pdf.page(i, w).ok())) {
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
                View::List { items, all, at } => {
                    if items.is_empty() {
                        p.text(tr("Nothing in here"), r, center(13.0, 400, c.faint));
                    }
                    for (i, it) in items.iter().enumerate() {
                        let q = rect(GAP, GAP + i as f32 * ROW - at, r.w - 2.0 * GAP, ROW);
                        if !p.sees(q) {
                            continue;
                        }
                        if i % 2 == 0 {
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
