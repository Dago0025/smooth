//! Looking into files: which one is selected in Explorer, what Windows knows about it, its pages, what is inside, and
//! the previews other programs bring along. Also the pipe through which other programs ask for a preview.
use crate::image::{self, Pixels};
use crate::util::{hwnd, id, take, text, to_local};
use crate::Post;
use smooth_core::look::{pipe, Ask, GUEST};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Data::Pdf::*;
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{ReadFile, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Com::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::SystemServices::SFGAO_FOLDER;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationElement};
use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC, VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// Which file.

fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn is_desktop(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
}
/// Whatever has the keyboard in a window.
fn focus(h: HWND) -> HWND {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        let t = GetWindowThreadProcessId(h, None);
        if t == 0 || GetGUIThreadInfo(t, &mut g).is_err() {
            return HWND::default();
        }
    }
    g.hwndFocus
}
/// Its class.
fn focused(h: HWND) -> String {
    class(focus(h))
}
/// Whether the keyboard is in a list of files of Explorer, or on the desktop. While a name is being changed, or in the
/// address and the search, it is somewhere else. Sends nothing to anybody, so the keyboard hook may ask.
pub fn in_files() -> bool {
    let h = unsafe { GetForegroundWindow() };
    let c = class(h);
    (c == "CabinetWClass" || is_desktop(&c)) && matches!(focused(h).as_str(), "DirectUIHWND" | "SysListView32")
}
/// Whether this window is in front, with nothing being typed in it.
pub fn in_front(owner: isize) -> bool {
    let h = unsafe { GetForegroundWindow() };
    owner != 0 && id(h) == owner && !focused(h).contains("Edit")
}
pub fn front() -> isize {
    unsafe { id(GetForegroundWindow()) }
}
const WANTS: PCWSTR = w!("Smooth.Look.Wants");
/// The class of the window of the preview.
pub const PREVIEW: PCWSTR = w!("SmoothLook");
/// The preview says which keys it wants, on its window, where the keyboard hook can read it without asking anybody.
pub fn want(window: isize, keys: u32) {
    unsafe {
        let _ = SetPropW(hwnd(window), WANTS, Some(HANDLE(keys as usize as _)));
    }
}
/// What it wants while the keyboard is in that window, or in what another program shows inside the preview.
pub fn wanted(owner: isize) -> u32 {
    unsafe {
        let Ok(h) = FindWindowW(PREVIEW, None) else { return 0 };
        let all = GetPropW(h, WANTS).0 as usize as u32;
        // Not while a name is typed, or in the tree beside the files.
        if in_front(owner) && (!is_explorer(owner) || in_files()) {
            all & !GUEST
        } else if all & GUEST != 0 && GetForegroundWindow() == h && process(focus(h)) != process(h) {
            GUEST
        } else {
            0
        }
    }
}
fn process(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
/// Whether it is Explorer whose window this is, which can be asked what is selected.
pub fn is_explorer(owner: isize) -> bool {
    let c = class(hwnd(owner));
    c == "CabinetWClass" || is_desktop(&c)
}

/// The path of what is selected in a window of Explorer or on the desktop. The calling thread needs an apartment of its
/// own; Explorer may take a moment.
pub fn selected(owner: isize) -> Option<String> {
    unsafe {
        let view = files_of(owner)?;
        let items: IShellItemArray = view.Items(SVGIO_SELECTION).ok()?;
        // Of several, the one with the frame.
        let mut paths = (0..items.GetCount().ok()?.min(500)).filter_map(|i| path_of(&items.GetItemAt(i).ok()?));
        let first = paths.next()?;
        let framed = view.GetFocusedItem().ok().and_then(|i| nth(&view, i));
        Some(framed.filter(|f| *f == first || paths.any(|p| p == *f)).unwrap_or(first))
    }
}
/// Select the file that comes `by` places after `path` in a window of Explorer, in the order it has there. `None` if `path`
/// is not the one with the frame, unless it is `known` that it was chosen there and the frame has only moved on since;
/// nothing inside if there is no further one.
pub fn step(owner: isize, path: &str, by: i32, known: bool) -> Option<Option<String>> {
    unsafe {
        let view = files_of(owner)?;
        let mut i = view.GetFocusedItem().ok()?;
        if !known && !smooth_core::look::same(&nth(&view, i)?, path) {
            return None;
        }
        let n = view.ItemCount(SVGIO_ALLVIEW).ok()?;
        let (mut left, mut to) = (by.abs(), None);
        while left > 0 {
            i += by.signum();
            if i < 0 || i >= n {
                break;
            }
            // What is no file, like the bin on the desktop, is passed over.
            if let Some(p) = nth(&view, i) {
                to = Some((i, p));
                left -= 1;
            }
        }
        let Some((i, p)) = to else { return Some(None) };
        view.SelectItem(i, (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32).ok()?;
        Some(Some(p))
    }
}
pub fn is_arke(owner: isize) -> bool {
    class(hwnd(owner)) == "ArkeWindow"
}
/// Have Arke choose the file `by` places further. It goes by its own order and says itself what is chosen then, as if the
/// arrow key had been pressed there: down where files are below each other, right where they are side by side. There, left
/// and right would fold folders, or leave for another one.
pub fn step_arke(owner: isize, by: i32) {
    let vk = match (side_by_side(owner), by < 0) {
        (true, true) => VK_LEFT,
        (true, false) => VK_RIGHT,
        (false, true) => VK_UP,
        (false, false) => VK_DOWN,
    };
    unsafe {
        let code = (MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as isize) << 16 | 1 << 24 | 1;
        for i in 0..by.abs() {
            // It moves on from what it has drawn, so it needs a moment in between.
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
            let _ = PostMessageW(Some(hwnd(owner)), WM_KEYDOWN, WPARAM(vk.0 as usize), LPARAM(code));
            let _ = PostMessageW(Some(hwnd(owner)), WM_KEYUP, WPARAM(vk.0 as usize), LPARAM(code | 0xc000_0000u32 as i32 as isize));
        }
    }
}
/// Whether the files of a window lie next to each other, going by what it tells screen readers about the one that has the
/// keyboard, and those before and after it. What it was the last time counts while the keyboard is elsewhere.
fn side_by_side(owner: isize) -> bool {
    static LAST: AtomicBool = AtomicBool::new(false);
    let ask = || unsafe {
        let mut all = RECT::default();
        GetWindowRect(hwnd(owner), &mut all).ok()?;
        let tall = all.bottom - all.top;
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let walk = a.ControlViewWalker().ok()?;
        // It begins to tell only when it is asked, and until then the window itself seems to have the keyboard.
        for _ in 0..8 {
            let there = || {
                let e = a.GetFocusedElement().ok().filter(|e| e.CurrentNativeWindowHandle().is_ok_and(|h| h.is_invalid()))?;
                let r = e.CurrentBoundingRectangle().ok()?;
                // A whole column of files, with the next one beside it: in there they are below each other.
                if (r.bottom - r.top) * 5 > tall * 3 {
                    return Some(false);
                }
                let beside = |n: Result<IUIAutomationElement>| {
                    let n = n.ok()?.CurrentBoundingRectangle().ok()?;
                    (n.bottom > n.top).then(|| (r.top - n.top).abs() * 2 < r.bottom - r.top)
                };
                // At the end of a row only the one before is.
                let all = [beside(walk.GetNextSiblingElement(&e)), beside(walk.GetPreviousSiblingElement(&e))];
                all.iter().flatten().copied().reduce(|a, b| a || b)
            };
            if let Some(b) = there() {
                return Some(b);
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        None
    };
    if front() == owner {
        LAST.store(ask().unwrap_or(false), Relaxed);
    }
    LAST.load(Relaxed)
}
/// Where a file is among those around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: usize,
    pub of: usize,
    /// They lie next to each other, so left and right lead from one to the next.
    pub aside: bool,
}
pub fn place(owner: isize, path: &str) -> Option<Place> {
    let there = || unsafe {
        let view = files_of(owner)?;
        let i = view.GetFocusedItem().ok()?;
        if !smooth_core::look::same(&nth(&view, i)?, path) {
            return None;
        }
        let how = view.GetCurrentViewMode().ok()? as i32;
        Some(Place { at: i as usize, of: view.ItemCount(SVGIO_ALLVIEW).ok()? as usize, aside: how != FVM_DETAILS.0 && how != FVM_CONTENT.0 })
    };
    is_explorer(owner).then(there).flatten().or_else(|| {
        let (_, all, i) = around(path)?;
        Some(Place { at: i, of: all.len(), aside: false })
    })
}
/// The folder of a file, what is in it, and which of it the file is.
fn around(path: &str) -> Option<(&std::path::Path, Vec<Item>, usize)> {
    let p = std::path::Path::new(path);
    let (dir, name) = (p.parent()?, p.file_name()?.to_string_lossy());
    let (all, _) = folder(&dir.to_string_lossy(), usize::MAX).ok()?;
    let i = all.iter().position(|i| i.name.eq_ignore_ascii_case(&name))?;
    Some((dir, all, i))
}
/// The file `by` places further in the same folder, by name.
pub fn neighbour(path: &str, by: i32) -> Option<String> {
    let (dir, all, i) = around(path)?;
    let to = all.get(usize::try_from(i as i64 + by as i64).ok()?)?;
    Some(dir.join(&to.name).to_string_lossy().into_owned())
}
fn path_of(i: &IShellItem) -> Option<String> {
    unsafe { i.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take) }
}
fn nth(view: &IFolderView, i: i32) -> Option<String> {
    unsafe {
        let folder: IShellFolder = view.GetFolder().ok()?;
        let child = view.Item(i).ok()?;
        let item: Option<IShellItem> = SHCreateItemWithParent(None, &folder, child).ok();
        CoTaskMemFree(Some(child as _));
        path_of(&item?)
    }
}
/// What shows the files in a window of Explorer.
fn files_of(owner: isize) -> Option<IFolderView> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        let view = if is_desktop(&class(hwnd(owner))) {
            let (desktop, none, mut h) = (VARIANT::from(CSIDL_DESKTOP as i32), VARIANT::default(), 0);
            view_of(&all.FindWindowSW(&desktop, &none, SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH).ok()?)?.1
        } else {
            // One window has several tabs, and each is a window to this list. The one in front is the first child.
            let tab = FindWindowExW(Some(hwnd(owner)), None, w!("ShellTabWindowClass"), None).unwrap_or_default();
            let mut found = None;
            for i in 0..all.Count().ok()? {
                let Ok(d) = all.Item(&VARIANT::from(i)) else { continue };
                let Some((h, v)) = view_of(&d) else { continue };
                if h == tab || tab.is_invalid() && GetAncestor(h, GA_ROOT) == hwnd(owner) {
                    found = Some(v);
                    break;
                }
            }
            found?
        };
        view.cast().ok()
    }
}
/// The window of a tab, and what shows its files.
fn view_of(d: &IDispatch) -> Option<(HWND, IShellView)> {
    unsafe {
        let b: IShellBrowser = d.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()?;
        Some((b.GetWindow().ok()?, b.QueryActiveShellView().ok()?))
    }
}

// What is known about it.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub folder: bool,
    /// What Windows calls such files.
    pub sort: String,
    pub size: u64,
    /// When it was changed, in local time.
    pub changed: Option<i64>,
    /// In the cloud, and only its name here.
    pub online: bool,
}
/// `None` if it is not there, or not for us.
pub fn facts(path: &str) -> Option<Facts> {
    use std::os::windows::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    let mut i = SHFILEINFOW::default();
    unsafe { SHGetFileInfoW(&HSTRING::from(path), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME) };
    let changed = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| to_local(d.as_secs() as i64));
    Some(Facts { folder: m.is_dir(), sort: text(&i.szTypeName), size: m.len(), changed, online: !m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 != 0 })
}
/// Its first bytes.
pub fn head(path: &str, max: usize) -> std::io::Result<Vec<u8>> {
    let mut v = vec![];
    std::fs::File::open(path)?.take(max as u64).read_to_end(&mut v)?;
    Ok(v)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
    pub size: u64,
}
/// Folders first, then by name as in Explorer: 2 before 10.
fn sort(v: &mut [Item]) {
    v.sort_by_cached_key(|i| (!i.folder, Name(HSTRING::from(&i.name))));
}
#[derive(PartialEq, Eq)]
pub(crate) struct Name(pub HSTRING);
impl Ord for Name {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        unsafe { StrCmpLogicalW(&self.0, &o.0) }.cmp(&0)
    }
}
impl PartialOrd for Name {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
/// What is in a folder: folders first, then by name. At most `max`, and how many there are.
pub fn folder(path: &str, max: usize) -> std::io::Result<(Vec<Item>, usize)> {
    use std::os::windows::fs::MetadataExt;
    let mut v: Vec<Item> = std::fs::read_dir(path)?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            // Hidden files stay hidden.
            (m.file_attributes() & 2 == 0).then(|| Item { name: e.file_name().to_string_lossy().into_owned(), folder: m.is_dir(), size: m.len() })
        })
        .collect();
    sort(&mut v);
    let n = v.len();
    v.truncate(max);
    Ok((v, n))
}
/// What is in an archive, as far as Windows can open it: the first level.
pub fn archive(path: &str, max: usize) -> Result<(Vec<Item>, usize)> {
    unsafe {
        let it: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let all: IEnumShellItems = it.BindToHandler(None, &BHID_EnumItems)?;
        let (mut v, mut n) = (vec![], 0);
        loop {
            let (mut one, mut got) = ([None], 0);
            if all.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            n += 1;
            if v.len() < max {
                let size = i.cast::<IShellItem2>().and_then(|i| i.GetUInt64(&windows::Win32::Storage::EnhancedStorage::PKEY_Size)).unwrap_or(0);
                let folder = i.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.contains(SFGAO_FOLDER));
                v.push(Item { name: take(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?), folder, size });
            }
        }
        sort(&mut v);
        Ok((v, n))
    }
}

// Pages.

pub struct Pdf {
    doc: PdfDocument,
    /// Width and height of the pages, in units of the interface.
    pub sizes: Vec<(f32, f32)>,
    pub pages: usize,
}
/// Nobody scrolls through more in a preview.
const PAGES: u32 = 1000;
impl Pdf {
    pub fn open(path: &str) -> Result<Pdf> {
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        let doc = PdfDocument::LoadFromFileAsync(&f)?.join()?;
        let pages = doc.PageCount()?;
        let mut sizes = vec![];
        for i in 0..pages.min(PAGES) {
            let s = doc.GetPage(i)?.Size()?;
            sizes.push((s.Width.max(1.0), s.Height.max(1.0)));
        }
        Ok(Pdf { doc, sizes, pages: pages as usize })
    }
    /// A page as a picture of that width.
    pub fn page(&self, i: usize, w: u32) -> Result<Pixels> {
        let page = self.doc.GetPage(i as u32)?;
        let o = PdfPageRenderOptions::new()?;
        o.SetDestinationWidth(w)?;
        let s = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
        let n = s.Size()? as u32;
        let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
        r.LoadAsync(n)?.join()?;
        let mut b = vec![0u8; n as usize];
        r.ReadBytes(&mut b)?;
        image::decode(&b, 0)
    }
}

/// A file the way the parts of Windows for music and films want it.
pub fn media(path: &str) -> Result<windows::Media::Core::MediaSource> {
    windows::Media::Core::MediaSource::CreateFromStorageFile(&StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?)
}

// Previews other programs bring along, as in the preview pane of Explorer.

/// The one for text; ours does better.
const PLAIN: GUID = GUID::from_u128(0x1531d583_8375_4d3f_b5fb_d23bbd169f22);

/// Who shows files like this one.
pub fn handler(path: &str) -> Option<GUID> {
    let ext = std::path::Path::new(path).extension()?.to_string_lossy().into_owned();
    let (mut b, mut n) = ([0u16; 64], 64);
    unsafe {
        AssocQueryStringW(ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, &HSTRING::from(format!(".{ext}")), w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}"), Some(PWSTR(b.as_mut_ptr())), &mut n)
            .ok()
            .ok()?;
        let g = CLSIDFromString(&HSTRING::from(text(&b))).ok()?;
        (g != PLAIN).then_some(g)
    }
}
/// A preview drawn by another program into a window of ours. It runs in a process of its own.
pub struct Guest(IPreviewHandler);
impl Guest {
    pub fn show(who: &GUID, path: &str, window: isize, w: i32, h: i32) -> Result<Guest> {
        unsafe {
            let p: IPreviewHandler = CoCreateInstance(who, None, CLSCTX_LOCAL_SERVER)?;
            let file = HSTRING::from(path);
            // Every one of them takes its file in another way.
            let stream = || -> Result<()> { p.cast::<IInitializeWithStream>()?.Initialize(&SHCreateStreamOnFileEx(&file, STGM_READ.0 | STGM_SHARE_DENY_NONE.0, 0, false, None)?, STGM_READ.0) };
            let item = || -> Result<()> { p.cast::<IInitializeWithItem>()?.Initialize(&SHCreateItemFromParsingName::<_, _, IShellItem>(&file, None)?, STGM_READ.0) };
            let name = || -> Result<()> { p.cast::<IInitializeWithFile>()?.Initialize(&file, STGM_READ.0) };
            stream().or_else(|_| item()).or_else(|_| name())?;
            let g = Guest(p);
            g.0.SetWindow(hwnd(window), &RECT { left: 0, top: 0, right: w, bottom: h })?;
            g.0.DoPreview()?;
            Ok(g)
        }
    }
    pub fn resize(&self, w: i32, h: i32) {
        unsafe {
            let _ = self.0.SetRect(&RECT { left: 0, top: 0, right: w, bottom: h });
        }
    }
}
impl Drop for Guest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Unload();
        }
    }
}

// Other programs.

/// Who we are, as Windows writes it.
pub fn sid() -> Option<String> {
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        // As numbers with room for eight bytes each, so that the pointer in it lies where it should.
        let (mut b, mut n) = ([0u64; 32], 0);
        let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(t);
        r.ok()?;
        let mut s = PWSTR::null();
        ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}
fn pipe_path() -> Option<String> {
    Some(format!(r"\\.\pipe\{}", pipe(&sid()?)))
}
/// No path is longer than this many bytes.
const LINE: usize = 100_000;

/// Listen for programs that ask for a preview, one line at a time, for as long as `on` says so. Sleeps in between. Only
/// programs of the same user can write there, and only from this computer.
pub fn listen(on: fn() -> bool, post: Post<Ask>) {
    let Some(name) = pipe_path() else { return };
    unsafe {
        let how = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // Fails if there is one already, which belongs to another copy.
        let p = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, how, 1, 0, 4096, 0, None);
        if p.is_invalid() {
            return;
        }
        while on() {
            // Somebody may have been quicker than we were, and even be gone again.
            if ConnectNamedPipe(p, None).is_err_and(|e| ![ERROR_PIPE_CONNECTED, ERROR_NO_DATA].iter().any(|k| k.to_hresult() == e.code())) {
                break;
            }
            let (mut line, mut b) = (vec![], [0u8; 4096]);
            while !line.contains(&b'\n') && line.len() < LINE {
                let mut n = 0;
                if ReadFile(p, Some(&mut b), Some(&mut n), None).is_err() || n == 0 {
                    break;
                }
                line.extend_from_slice(&b[..n as usize]);
            }
            let _ = DisconnectNamedPipe(p);
            let line = line.split(|b| *b == b'\n').next().unwrap_or_default();
            if let Some(a) = std::str::from_utf8(line).ok().and_then(Ask::read).filter(|_| on()) {
                post(a);
            }
        }
        let _ = CloseHandle(p);
    }
}
/// Wake up whoever listens, so that it asks whether it still should.
pub fn nudge() {
    if let Some(p) = pipe_path() {
        let _ = std::fs::OpenOptions::new().write(true).open(p);
    }
}

/// A thread for talking to the shell of Windows, whose parts want an apartment.
pub fn thread(name: &str, f: impl FnOnce() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    let run = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        f();
    };
    std::thread::Builder::new().name(name.into()).spawn(run).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_with_numbers() {
        let i = |name: &str, folder| Item { name: name.into(), folder, size: 0 };
        let mut v = [i("file 10", false), i("File 2", false), i("z", true), i("a", false)];
        sort(&mut v);
        assert_eq!(v.map(|i| i.name), ["z", "a", "File 2", "file 10"]);
    }
}
