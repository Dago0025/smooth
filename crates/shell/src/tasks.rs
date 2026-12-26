//! Talks to the script that hands over the tasks of Google. One question after the other, so that the last answer is
//! also the newest. The address opens the tasks to whoever has it, so it is kept encrypted.
use crate::jobs::{Link, Msg};
use smooth_core::date::Date;
use smooth_core::google_tasks::{self as gt, Task};
use smooth_core::i18n::tr;
use smooth_core::store::{write_atomic, Todo};
use smooth_platform::util::{self, data_dir, thread};
use smooth_platform::web;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;

pub enum News {
    /// Whether there is an address, and what was there the last time.
    Known(bool, Option<Vec<Task>>),
    /// The tasks as they are now, and the to-dos of this computer that have arrived there.
    Now(Vec<Task>, Vec<String>),
    /// What went wrong, and whether the user was waiting for it.
    Failed(String, bool),
}
enum Ask {
    Look,
    Tick(Task, bool),
    Add(Vec<Todo>, Date),
}

/// How many questions there have been. An answer counts only while it is the last one.
static ASKED: AtomicU64 = AtomicU64::new(0);

fn file() -> PathBuf {
    data_dir().join("google-tasks.bin")
}
fn copy() -> PathBuf {
    data_dir().join("google-tasks.json")
}
fn address() -> Option<String> {
    std::fs::read(file()).ok().and_then(|b| util::seal(&b, true)).and_then(|b| String::from_utf8(b).ok())
}
/// Remember the address of the script. Says whether it could be one.
pub fn introduce(text: &str) -> bool {
    gt::address(text).and_then(|a| util::seal(a.as_bytes(), false)).is_some_and(|b| write_atomic(&file(), &b).is_ok())
}
pub fn forget() {
    // What is on its way is not wanted any more.
    ASKED.fetch_add(1, SeqCst);
    let _ = (std::fs::remove_file(file()), std::fs::remove_file(copy()));
}
/// What is known before anybody was asked.
pub fn start(link: &Link) {
    let link = link.clone();
    thread("tasks", move || {
        let linked = address().is_some();
        let old = std::fs::read_to_string(copy()).ok().filter(|_| linked).and_then(|t| gt::read(&t).ok());
        link.send(Msg::Tasks(News::Known(linked, old)));
    });
}
pub fn look(link: &Link) {
    ask(link, Ask::Look);
}
pub fn tick(link: &Link, t: &Task, done: bool) {
    ask(link, Ask::Tick(t.clone(), done));
}
pub fn add(link: &Link, todos: Vec<Todo>, today: Date) {
    ask(link, Ask::Add(todos, today));
}

fn ask(link: &Link, a: Ask) {
    static LINE: OnceLock<Sender<(u64, Ask)>> = OnceLock::new();
    let line = LINE.get_or_init(|| {
        let (tx, rx) = channel();
        let link = link.clone();
        thread("tasks", move || {
            for (n, a) in rx {
                one(&link, n, a);
            }
        });
        tx
    });
    let _ = line.send((ASKED.fetch_add(1, SeqCst) + 1, a));
}
fn one(link: &Link, n: u64, a: Ask) {
    let last = || ASKED.load(SeqCst) == n;
    // Somebody has asked again since; that answer will do.
    if matches!(a, Ask::Look) && !last() {
        return;
    }
    let Some(url) = address() else { return };
    let (body, waiting) = match &a {
        Ask::Look => (None, false),
        Ask::Tick(t, done) => (Some(gt::tick(t, *done)), true),
        Ask::Add(v, today) => (Some(gt::add(v, *today)), false),
    };
    let headers = if body.is_some() { "Content-Type: application/json; charset=utf-8" } else { "" };
    let r = match web::ask(&url, headers, body.as_deref()) {
        Ok((_, text)) => gt::read(&text).map(|v| (v, text)).map_err(|e| e.unwrap_or_else(|| tr("Google wants a sign-in there: deploy the script for “Anyone”").into())),
        Err(e) => Err(e.message()),
    };
    match r {
        Ok((tasks, text)) => {
            let arrived = if let Ask::Add(v, _) = a { v.into_iter().map(|t| t.key).collect() } else { vec![] };
            if last() {
                let _ = write_atomic(&copy(), text.as_bytes());
                link.send(Msg::Tasks(News::Now(tasks, arrived)));
            } else if !arrived.is_empty() && address().is_some() {
                // The list is old already, but these are there and must not go twice.
                link.send(Msg::Tasks(News::Now(tasks, arrived)));
            }
        }
        Err(e) => link.send(Msg::Tasks(News::Failed(e, waiting))),
    }
}
