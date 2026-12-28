//! Books of pictures in an archive (CBZ, CBR and their like). Windows brings a library that opens all of these, the one
//! behind `tar` and the archives in Explorer, so nothing has to be added for RAR.
use crate::image::{self, Pixels};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;

type Ptr = *mut c_void;
type Plain = unsafe extern "C" fn(Ptr) -> i32;
/// The parts of the library that are used here.
struct Library {
    new: unsafe extern "C" fn() -> Ptr,
    filters: Plain,
    formats: Plain,
    open: unsafe extern "C" fn(Ptr, *const u16, usize) -> i32,
    next: unsafe extern "C" fn(Ptr, *mut Ptr) -> i32,
    name: unsafe extern "C" fn(Ptr) -> *const u16,
    data: unsafe extern "C" fn(Ptr, *mut c_void, usize) -> isize,
    free: Plain,
}
impl Library {
    fn load() -> Result<Library> {
        unsafe {
            let l = LoadLibraryExW(w!("archiveint.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            macro_rules! get {
                ($name:literal, $what:ty) => {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $what>(GetProcAddress(l, PCSTR(concat!($name, "\0").as_ptr())).ok_or_else(Error::from_thread)?)
                };
            }
            Ok(Library {
                new: get!("archive_read_new", unsafe extern "C" fn() -> Ptr),
                filters: get!("archive_read_support_filter_all", Plain),
                formats: get!("archive_read_support_format_all", Plain),
                open: get!("archive_read_open_filename_w", unsafe extern "C" fn(Ptr, *const u16, usize) -> i32),
                next: get!("archive_read_next_header", unsafe extern "C" fn(Ptr, *mut Ptr) -> i32),
                name: get!("archive_entry_pathname_w", unsafe extern "C" fn(Ptr) -> *const u16),
                data: get!("archive_read_data", unsafe extern "C" fn(Ptr, *mut c_void, usize) -> isize),
                free: get!("archive_read_free", Plain),
            })
        }
    }
}

/// An open archive. It can only be read forwards.
struct Reader {
    a: Ptr,
    /// The file that comes next.
    at: usize,
}
// Used by one thread at a time, which is all the library asks for.
unsafe impl Send for Reader {}

/// No page is larger than this.
const MOST: usize = 256 << 20;
/// No side of a page is shown larger.
const SIDE: u32 = 4096;

pub struct Comic {
    lib: Library,
    path: HSTRING,
    /// The places of the pages in the archive, in the order they are read.
    pages: Vec<usize>,
    reader: Mutex<Option<Reader>>,
    /// Another one for the small pictures, so that neither has to go back for the other.
    small: Mutex<Option<Reader>>,
    /// The page that is looked at. Whoever wants another one far from it is too late.
    pub now: AtomicUsize,
}
impl Comic {
    pub fn open(path: &str) -> Result<Comic> {
        let mut c = Comic { lib: Library::load()?, path: HSTRING::from(path), pages: vec![], reader: Mutex::new(None), small: Mutex::new(None), now: AtomicUsize::new(0) };
        let mut r = c.start()?;
        let mut found = vec![];
        while let Some(name) = c.next(&mut r) {
            if smooth_core::look::is_page(&name) {
                found.push((crate::look::Name(HSTRING::from(name)), r.at - 1));
            }
        }
        c.end(r);
        found.sort();
        c.pages = found.into_iter().map(|f| f.1).collect();
        if c.pages.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok(c)
    }
    pub fn len(&self) -> usize {
        self.pages.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }
    fn start(&self) -> Result<Reader> {
        unsafe {
            let r = Reader { a: (self.lib.new)(), at: 0 };
            if r.a.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            (self.lib.filters)(r.a);
            (self.lib.formats)(r.a);
            if (self.lib.open)(r.a, self.path.as_ptr(), 1 << 18) != 0 {
                self.end(r);
                return Err(E_FAIL.into());
            }
            Ok(r)
        }
    }
    fn end(&self, r: Reader) {
        unsafe { (self.lib.free)(r.a) };
    }
    /// Go to the next file, and say its name. `None` at the end, or where the archive is damaged.
    fn next(&self, r: &mut Reader) -> Option<String> {
        const WARNING: i32 = -20;
        unsafe {
            let mut entry = std::ptr::null_mut();
            if !matches!((self.lib.next)(r.a, &mut entry), 0 | WARNING) {
                return None;
            }
            r.at += 1;
            let n = (self.lib.name)(entry);
            Some(if n.is_null() { String::new() } else { PCWSTR(n).to_string().unwrap_or_default() })
        }
    }
    /// A page as a picture. Slow, and in some archives slower the further back it is.
    pub fn page(&self, i: usize) -> Option<Pixels> {
        self.read(&self.reader, i, SIDE, || i.abs_diff(self.now.load(Relaxed)) <= 1)
    }
    /// The same, with no side longer than that. `wanted` is asked once it is its turn.
    pub fn small(&self, i: usize, side: u32, wanted: impl Fn() -> bool) -> Option<Pixels> {
        self.read(&self.small, i, side, wanted)
    }
    fn read(&self, slot: &Mutex<Option<Reader>>, i: usize, side: u32, wanted: impl Fn() -> bool) -> Option<Pixels> {
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        if !wanted() {
            return None;
        }
        let to = *self.pages.get(i)?;
        // Going on is quick; to go back it is opened again.
        let mut r = match slot.take() {
            Some(r) if r.at <= to => r,
            old => {
                if let Some(r) = old {
                    self.end(r);
                }
                self.start().ok()?
            }
        };
        while r.at <= to {
            if self.next(&mut r).is_none() {
                self.end(r);
                return None;
            }
        }
        let mut v = vec![];
        let mut part = vec![0u8; 1 << 18];
        let whole = loop {
            let n = unsafe { (self.lib.data)(r.a, part.as_mut_ptr() as _, part.len()) };
            match usize::try_from(n) {
                Ok(0) => break true,
                Ok(n) if v.len() + n <= MOST => v.extend_from_slice(&part[..n]),
                _ => break false,
            }
        };
        *slot = Some(r);
        drop(slot);
        whole.then(|| image::decode(&v, side).ok()).flatten()
    }
}
impl Drop for Comic {
    fn drop(&mut self) {
        for r in [self.reader.get_mut().ok().and_then(|r| r.take()), self.small.get_mut().ok().and_then(|r| r.take())].into_iter().flatten() {
            self.end(r);
        }
    }
}
