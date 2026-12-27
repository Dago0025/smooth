//! Looking into files with the space bar. The preview is a program of its own (`viewer.rs`): it loads parts of other
//! programs, and whatever those do, the bar stays. This is what starts it and tells it what to show.
use crate::viewer;
use smooth_core::look::Ask;
use smooth_platform::{keys, look, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Want {
    /// Space was pressed on something.
    Space,
    Away,
    /// Tab: the keyboard goes there.
    In,
    /// A key it wants.
    Press(u32),
    /// Another program asks.
    Asked(Ask),
}

static WORKER: Mutex<Option<Sender<Want>>> = Mutex::new(None);
static LISTENING: AtomicBool = AtomicBool::new(false);
/// The process with the preview, while there is one.
static VIEWER: AtomicU32 = AtomicU32::new(0);

fn on() -> bool {
    keys::LOOK.load(Relaxed)
}

/// Whether there is such a thing. Nothing runs in the meantime: both threads sleep until they are asked.
pub fn set(to: bool) {
    let was = keys::LOOK.swap(to, SeqCst);
    if !to {
        if was {
            close();
            look::nudge();
        }
        return;
    }
    let mut w = WORKER.lock().unwrap();
    if w.is_none() {
        let (tx, rx) = channel();
        look::thread("look", move || work(&rx));
        *w = Some(tx);
    }
    if !LISTENING.swap(true, SeqCst) {
        util::thread("look-pipe", || {
            look::listen(on, Arc::new(|a| want(Want::Asked(a))));
            LISTENING.store(false, SeqCst);
        });
    }
}
pub fn want(w: Want) {
    if let Some(tx) = WORKER.lock().unwrap().as_ref() {
        let _ = tx.send(w);
    }
}
/// Close the preview, without waiting for it.
pub fn close() {
    if let Some(h) = viewer::window() {
        unsafe {
            let _ = PostMessageW(Some(util::hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

fn work(rx: &Receiver<Want>) {
    for w in rx {
        if !on() {
            continue;
        }
        let front = look::front();
        // While a preview comes up, what is in front may be that, or nothing at all. The files are where they were.
        let was = keys::LOOKING.load(SeqCst);
        let owner = if matches!(w, Want::Asked(Ask::Switch(_))) && was != 0 && !look::is_explorer(front) && !look::is_arke(front) { was } else { front };
        let ask = match w {
            Want::Away => Ask::Close,
            Want::In => Ask::Focus,
            Want::Press(k) => Ask::Key(k),
            Want::Asked(a) => a,
            Want::Space if look::is_explorer(owner) => {
                // Explorer gets the key as well, and selects what only had the frame.
                std::thread::sleep(Duration::from_millis(30));
                match look::selected(owner) {
                    Some(p) => Ask::Toggle(p),
                    // Nothing selected, or something that is no file, such as This PC.
                    None => Ask::Close,
                }
            }
            Want::Space => continue,
        };
        tell(&ask, owner);
    }
}

fn tell(ask: &Ask, owner: isize) {
    let mut there = viewer::window();
    // It may be on its way.
    for _ in 0..50 {
        if there.is_some() || VIEWER.load(SeqCst) == 0 || viewer::leaving() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        there = viewer::window();
    }
    if let Some(h) = there {
        if send(h, ask, owner) {
            if !matches!(ask, Ask::Close | Ask::Focus | Ask::Key(_)) {
                keys::LOOKING.store(owner, SeqCst);
            }
            return;
        }
        // Somebody's preview does not let go of it. This is why it is a process of its own.
        end(h);
        if matches!(ask, Ask::Toggle(_)) {
            return;
        }
    }
    if let Ask::Toggle(path) = ask {
        start(path, owner);
    }
}

fn start(path: &str, owner: isize) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(mut child) = Command::new(exe).args([viewer::FLAG, path, &owner.to_string()]).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn() else { return };
    let pid = child.id();
    VIEWER.store(pid, SeqCst);
    keys::LOOKING.store(owner, SeqCst);
    util::thread("look-end", move || {
        let _ = child.wait();
        // Unless the next one is there already.
        if VIEWER.compare_exchange(pid, 0, SeqCst, SeqCst).is_ok() {
            keys::LOOKING.store(0, SeqCst);
        }
    });
}

/// `false` if there was no answer.
pub fn send(h: isize, ask: &Ask, owner: isize) -> bool {
    let line = ask.line();
    let d = COPYDATASTRUCT { dwData: owner as usize, cbData: line.len() as u32, lpData: line.as_ptr() as _ };
    unsafe { SendMessageTimeoutW(util::hwnd(h), WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 1500, None).0 != 0 }
}
fn end(h: isize) {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(util::hwnd(h), Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return;
        }
        if let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(p, 1);
            let _ = CloseHandle(p);
        }
    }
}
