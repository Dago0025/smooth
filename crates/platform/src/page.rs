//! A web page in a window of ours, drawn by the browser that is part of Windows (WebView2). It is for looking at a file: the
//! page may run its scripts, as it would be empty otherwise in many cases, but it cannot lead anywhere else, open windows,
//! save files or ask for anything, and nothing of it is kept.
use crate::util::{data_dir, hwnd};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    /// The browser behind all pages. The next one is there sooner if it stays.
    static BROWSER: RefCell<Option<ICoreWebView2Environment>> = const { RefCell::new(None) };
}

pub struct Page {
    inner: Rc<Inner>,
}
struct Inner {
    url: String,
    /// The window it is in, and the one that gets the keys the page has no use for.
    host: isize,
    keys: isize,
    /// How large it is shown.
    zoom: Cell<f64>,
    page: RefCell<Option<ICoreWebView2Controller>>,
    /// Nobody wants to see it any more.
    gone: Cell<bool>,
    done: Box<dyn Fn(bool)>,
}

impl Page {
    /// Show an address in the window `host`. `done` is called once: `true` when there is something to see, `false` if there
    /// is no such browser. The keys that choose files go to the window `keys`.
    pub fn show(url: String, host: isize, keys: isize, zoom: f64, done: impl Fn(bool) + 'static) -> Page {
        let inner = Rc::new(Inner { url, host, keys, zoom: Cell::new(zoom), page: RefCell::new(None), gone: Cell::new(false), done: Box::new(done) });
        let to = inner.clone();
        let begin = move |e: &ICoreWebView2Environment| {
            if open(e, &to).is_err() {
                (to.done)(false);
            }
        };
        match BROWSER.with_borrow(|b| b.clone()) {
            Some(e) => begin(&e),
            None => {
                let failed = inner.clone();
                let ready = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, e| {
                    match e.filter(|_| r.is_ok()) {
                        Some(e) => {
                            BROWSER.set(Some(e.clone()));
                            begin(&e);
                        }
                        None => (failed.done)(false),
                    }
                    Ok(())
                }));
                let dir = HSTRING::from(data_dir().join("web").as_os_str());
                if unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, None, &ready) }.is_err() {
                    (inner.done)(false);
                }
            }
        }
        Page { inner }
    }
    /// The window has another size.
    pub fn resize(&self) {
        if let Some(c) = &*self.inner.page.borrow() {
            fit(c, self.inner.host);
        }
    }
    pub fn zoom(&self, to: f64) {
        self.inner.zoom.set(to);
        if let Some(c) = &*self.inner.page.borrow() {
            let _ = unsafe { c.SetZoomFactor(to) };
        }
    }
    /// So many windows further down; without end to the first or the last line.
    pub fn scroll(&self, by: f32) {
        let to = if by.is_finite() { format!("scrollBy(0,innerHeight*{by})") } else { format!("scrollTo(0,{})", if by < 0.0 { "0" } else { "document.documentElement.scrollHeight" }) };
        if let Some(v) = self.inner.page.borrow().as_ref().and_then(|c| unsafe { c.CoreWebView2() }.ok()) {
            let _ = unsafe { v.ExecuteScript(&HSTRING::from(to), None) };
        }
    }
}
impl Drop for Page {
    fn drop(&mut self) {
        self.inner.gone.set(true);
        if let Some(c) = self.inner.page.take() {
            let _ = unsafe { c.Close() };
        }
    }
}

fn fit(c: &ICoreWebView2Controller, host: isize) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd(host), &mut r);
        let _ = c.SetBounds(r);
    }
}
fn open(e: &ICoreWebView2Environment, to: &Rc<Inner>) -> Result<()> {
    let inner = to.clone();
    let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
        let Some(c) = c.filter(|_| r.is_ok()) else {
            if !inner.gone.get() {
                (inner.done)(false);
            }
            return Ok(());
        };
        if inner.gone.get() {
            return unsafe { c.Close() };
        }
        if set_up(&c, &inner).is_err() {
            let _ = unsafe { c.Close() };
            (inner.done)(false);
            return Ok(());
        }
        inner.page.replace(Some(c));
        Ok(())
    }));
    unsafe {
        // Leaves no history, cookies or files behind.
        if let Ok(e) = e.cast::<ICoreWebView2Environment10>() {
            let o = e.CreateCoreWebView2ControllerOptions()?;
            o.SetIsInPrivateModeEnabled(true)?;
            return e.CreateCoreWebView2ControllerWithOptions(hwnd(to.host), &o, &ready);
        }
        e.CreateCoreWebView2Controller(hwnd(to.host), &ready)
    }
}
/// Text that Windows has made for us.
fn owned(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if get(&mut p).is_err() || p.is_null() {
        return String::new();
    }
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn set_up(c: &ICoreWebView2Controller, inner: &Rc<Inner>) -> Result<()> {
    unsafe {
        let v = c.CoreWebView2()?;
        let s = v.Settings()?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetAreDefaultScriptDialogsEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsWebMessageEnabled(false)?;
        s.SetAreHostObjectsAllowed(false)?;
        if let Ok(s) = s.cast::<ICoreWebView2Settings3>() {
            // Printing, saving, searching.
            s.SetAreBrowserAcceleratorKeysEnabled(false)?;
        }
        // It is only a look, and should not begin to talk.
        if let Ok(v) = v.cast::<ICoreWebView2_8>() {
            v.SetIsMuted(true)?;
        }
        let mut t = 0i64;
        // Only the file itself, and places within it.
        let first: RefCell<Option<String>> = RefCell::new(None);
        v.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let to = owned(|p| a.Uri(p));
                let page = to.split('#').next().unwrap_or_default().to_string();
                let mut first = first.borrow_mut();
                match &*first {
                    Some(f) if *f != page => a.SetCancel(true),
                    Some(_) => Ok(()),
                    None => {
                        *first = Some(page);
                        Ok(())
                    }
                }
            })),
            &mut t,
        )?;
        v.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetHandled(true)))), &mut t)?;
        v.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)))), &mut t)?;
        if let Ok(v) = v.cast::<ICoreWebView2_4>() {
            v.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetCancel(true)))), &mut t)?;
        }
        if let Ok(v) = v.cast::<ICoreWebView2_18>() {
            // `mailto:` and the like.
            v.add_LaunchingExternalUriScheme(&LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, a| a.map_or(Ok(()), |a| a.SetCancel(true)))), &mut t)?;
        }
        // Once there is something to see; a page may go on loading for long.
        let (once, shown) = (Cell::new(false), inner.clone());
        v.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |_, _| {
                if !once.replace(true) && !shown.gone.get() {
                    (shown.done)(true);
                }
                Ok(())
            })),
            &mut t,
        )?;
        let keys = inner.keys;
        c.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let (mut kind, mut k) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0u32);
                a.KeyEventKind(&mut kind)?;
                a.VirtualKey(&mut k)?;
                let free = [VK_CONTROL, VK_SHIFT, VK_MENU].iter().all(|v| GetKeyState(v.0 as i32) >= 0);
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && free && [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_ESCAPE].iter().any(|v| v.0 as u32 == k) {
                    a.SetHandled(true)?;
                    // Later: the answer to it may be the end of this page.
                    let _ = PostMessageW(Some(hwnd(keys)), WM_KEYDOWN, WPARAM(k as usize), LPARAM(0));
                }
                Ok(())
            })),
            &mut t,
        )?;
        if let Ok(c) = c.cast::<ICoreWebView2Controller2>() {
            // Paper, for the pages that say nothing about it.
            c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 255, G: 255, B: 255 })?;
        }
        fit(c, inner.host);
        c.SetZoomFactor(inner.zoom.get())?;
        c.SetIsVisible(true)?;
        v.Navigate(&HSTRING::from(inner.url.as_str()))
    }
}
