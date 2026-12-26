//! Fetches Google calendars. `smooth_core::google` knows what is asked and what the answers mean.
//!
//! The permissions lie encrypted in `google.bin`, readable only by this user on this computer. Copies of the
//! calendars are kept like those of the others, for the times without a network.
use crate::jobs::{Link, Msg};
use smooth_core::date::Date;
use smooth_core::google::{self as g, Account, Calendar, Client, Vault};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::store::{write_atomic, OwnEvent};
use smooth_platform::util::{self, data_dir, thread, to_local};
use smooth_platform::web;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub enum News {
    /// Whether there is a client; the accounts, and which of them have to sign in again.
    Accounts(bool, Vec<(String, bool)>),
    Calendars(Vec<Calendar>, Vec<Event>),
    SignedIn(String),
    /// It was given up, or this went wrong.
    NotSignedIn(Option<String>),
    Added,
    /// The event stays here, and this is why.
    NotAdded(OwnEvent, String),
}

/// How long the browser has.
const PATIENCE: Duration = Duration::from_secs(300);
const FORM: &str = "Content-Type: application/x-www-form-urlencoded";

/// Only the last of several that were started counts.
static SIGNING: AtomicU64 = AtomicU64::new(0);
static FETCHING: AtomicU64 = AtomicU64::new(0);
/// Permissions for an hour, by account, and when they end.
static TOKENS: LazyLock<Mutex<HashMap<String, (String, i64)>>> = LazyLock::new(Default::default);
/// Whoever changes the file holds this.
static FILE: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    data_dir().join("google.bin")
}
fn read() -> Vault {
    std::fs::read(file()).ok().and_then(|b| util::seal(&b, true)).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn change(f: impl FnOnce(&mut Vault)) -> bool {
    let _one = FILE.lock().unwrap();
    let mut v = read();
    f(&mut v);
    if v == Vault::default() {
        let _ = std::fs::remove_file(file());
        return true;
    }
    serde_json::to_vec(&v).ok().and_then(|b| util::seal(&b, false)).is_some_and(|b| write_atomic(&file(), &b).is_ok())
}
fn tokens() -> MutexGuard<'static, HashMap<String, (String, i64)>> {
    TOKENS.lock().unwrap()
}
fn tell(link: &Link, n: News) {
    link.send(Msg::Google(n));
}
fn accounts(link: &Link, broken: &[String]) {
    let v = read();
    tell(link, News::Accounts(v.client.is_some(), v.accounts.into_iter().map(|a| (a.email.clone(), broken.contains(&a.email))).collect()));
}

/// Remember the client from the file Google gave, by its path or its text. Says whether it was one.
pub fn introduce(text: &str) -> bool {
    // Explorer copies paths in quotes.
    let path = text.trim().trim_matches('"');
    let json = if text.trim_start().starts_with('{') { Some(text.to_string()) } else { std::fs::read_to_string(path).ok() };
    json.and_then(|j| g::client(&j)).is_some_and(|c| change(|v| v.client = Some(c)))
}
pub fn forget_client(link: &Link) {
    SIGNING.fetch_add(1, SeqCst);
    change(|v| v.client = None);
    accounts(link, &[]);
}

enum Trouble {
    /// The account has to sign in again.
    Revoked,
    Other(String),
}
fn send(url: &str, body: &str) -> Result<String, Trouble> {
    match web::ask(url, FORM, Some(body)) {
        Ok((200, t)) => Ok(t),
        Ok((_, t)) if g::revoked(&t) => Err(Trouble::Revoked),
        Ok((code, t)) => Err(Trouble::Other(some(g::error(&t), code))),
        Err(e) => Err(Trouble::Other(e.message())),
    }
}
fn some(e: String, code: u32) -> String {
    if e.is_empty() {
        format!("HTTP {code}")
    } else {
        e
    }
}
fn access(c: &Client, a: &Account) -> Result<String, Trouble> {
    let now = util::now();
    if let Some((t, _)) = tokens().get(&a.email).filter(|t| t.1 > now + 60) {
        return Ok(t.clone());
    }
    let body = g::form(&[("client_id", &c.id), ("client_secret", &c.secret), ("refresh_token", &a.refresh), ("grant_type", "refresh_token")]);
    let t = g::token(&send(g::TOKEN, &body)?).ok_or(Trouble::Other(String::new()))?;
    tokens().insert(a.email.clone(), (t.access.clone(), now + t.lasts));
    Ok(t.access)
}
fn get(url: &str, access: &str) -> Result<serde_json::Value, String> {
    match web::ask(url, &format!("Authorization: Bearer {access}"), None) {
        Ok((200, t)) => serde_json::from_str(&t).map_err(|e| e.to_string()),
        Ok((code, t)) => Err(some(g::error(&t), code)),
        Err(e) => Err(e.message()),
    }
}
/// All pages of a list as one.
fn all(url: impl Fn(&str) -> String, access: &str) -> Result<serde_json::Value, String> {
    let (mut items, mut page) = (vec![], String::new());
    for _ in 0..20 {
        let mut v = get(&url(&page), access)?;
        if let Some(serde_json::Value::Array(more)) = v.get_mut("items").map(serde_json::Value::take) {
            items.extend(more);
        }
        match g::page(&v) {
            Some(p) => page = p,
            None => break,
        }
    }
    Ok(serde_json::json!({ "items": items }))
}

fn copy(key: &str) -> PathBuf {
    data_dir().join("calendars").join(format!("google-{}.json", &util::sha256(key.as_bytes())[..16]))
}
fn forget_copies() {
    for f in std::fs::read_dir(data_dir().join("calendars")).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with("google-") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
/// The list, or without a network what it was the last time.
fn list(key: &str, access: Option<&str>, url: impl Fn(&str) -> String) -> serde_json::Value {
    match access.and_then(|a| all(url, a).ok()) {
        Some(v) => {
            let _ = write_atomic(&copy(key), v.to_string().as_bytes());
            v
        }
        None => std::fs::read_to_string(copy(key)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
    }
}

/// `shown`: what the user has decided about calendars; the others follow Google.
pub fn fetch(link: &Link, shown: BTreeMap<String, bool>) {
    let link = link.clone();
    let me = FETCHING.fetch_add(1, SeqCst) + 1;
    thread("google", move || {
        let v = read();
        let (mut calendars, mut events, mut broken) = (Vec::<Calendar>::new(), vec![], vec![]);
        let today = Date::of(util::local_now());
        if let Some(c) = &v.client {
            for a in &v.accounts {
                let token = match access(c, a) {
                    Ok(t) => Some(t),
                    Err(Trouble::Revoked) => {
                        broken.push(a.email.clone());
                        None
                    }
                    Err(Trouble::Other(_)) => None,
                };
                for k in g::calendars(&list(&a.email, token.as_deref(), g::list_url), &a.email) {
                    // Somebody else's calendar can be in the lists of several accounts.
                    if let Some(old) = calendars.iter_mut().find(|o| o.id == k.id) {
                        if k.writable && !old.writable {
                            (old.writable, old.account) = (true, k.account);
                        }
                        continue;
                    }
                    if shown.get(&k.id).copied().unwrap_or(k.selected || k.primary) {
                        let from = list(&format!("{}\n{}", a.email, k.id), token.as_deref(), |p| g::events_url(&k.id, today.add(-40), today.add(190), p));
                        events.extend(g::events(&from, &k, &to_local));
                    }
                    calendars.push(k);
                }
            }
        }
        if FETCHING.load(SeqCst) == me {
            accounts(&link, &broken);
            tell(&link, News::Calendars(calendars, events));
        }
    });
}

/// Open the browser and wait for what the user says there.
pub fn sign_in(link: &Link) {
    let link = link.clone();
    let me = SIGNING.fetch_add(1, SeqCst) + 1;
    thread("google sign-in", move || {
        let r = ask_user(me);
        // Stopped, or started again.
        if SIGNING.load(SeqCst) != me {
            return;
        }
        match r {
            Ok(email) => tell(&link, News::SignedIn(email)),
            Err(e) => tell(&link, News::NotSignedIn(e)),
        }
    });
}
pub fn stop_waiting() {
    SIGNING.fetch_add(1, SeqCst);
}
fn ask_user(me: u64) -> Result<String, Option<String>> {
    let c = read().client.ok_or(None)?;
    let failed = || Some(String::new());
    let door = TcpListener::bind("127.0.0.1:0").map_err(|e| Some(e.to_string()))?;
    door.set_nonblocking(true).map_err(|e| Some(e.to_string()))?;
    let back = format!("http://127.0.0.1:{}", door.local_addr().map_err(|e| Some(e.to_string()))?.port());
    let (state, verifier) = (g::base64(&util::random().ok_or_else(failed)?), g::base64(&util::random().ok_or_else(failed)?));
    let challenge = g::base64(&util::digest(verifier.as_bytes()).ok_or_else(failed)?);
    if !util::open(&g::consent(&c, &back, &state, &challenge)) {
        return Err(failed());
    }
    let until = Instant::now() + PATIENCE;
    let code = loop {
        if Instant::now() > until || SIGNING.load(SeqCst) != me {
            return Err(None);
        }
        match door.accept() {
            Ok((s, _)) => {
                if let Some(a) = hear(s, &state) {
                    break a;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    };
    let code = code.map_err(|e| if e == "access_denied" { None } else { Some(e) })?;
    let body = g::form(&[("client_id", &c.id), ("client_secret", &c.secret), ("code", &code), ("code_verifier", &verifier), ("redirect_uri", &back), ("grant_type", "authorization_code")]);
    let answer = send(g::TOKEN, &body).map_err(|t| match t {
        Trouble::Revoked => failed(),
        Trouble::Other(e) => Some(e),
    })?;
    let t = g::token(&answer).ok_or_else(failed)?;
    let refresh = t.refresh.clone().ok_or_else(failed)?;
    // The main calendar is named after the account. This also tells whether the calendar interface is switched on.
    let email = g::calendars(&all(g::list_url, &t.access).map_err(Some)?, "").into_iter().find(|c| c.primary).ok_or_else(failed)?.id;
    let saved = change(|v| {
        v.accounts.retain(|a| a.email != email);
        v.accounts.push(Account { email: email.clone(), refresh });
    });
    if !saved {
        return Err(failed());
    }
    tokens().insert(email.clone(), (t.access, util::now() + t.lasts));
    Ok(email)
}
/// One visit to the address the browser was given.
fn hear(mut s: TcpStream, state: &str) -> Option<Result<String, String>> {
    let _ = (s.set_nonblocking(false), s.set_read_timeout(Some(Duration::from_secs(2))), s.set_write_timeout(Some(Duration::from_secs(2))));
    let (mut got, mut b) = (vec![], [0u8; 2048]);
    while !got.windows(4).any(|w| w == b"\r\n\r\n") && got.len() < 32_768 {
        match s.read(&mut b) {
            Ok(n) if n > 0 => got.extend_from_slice(&b[..n]),
            _ => break,
        }
    }
    let a = g::answer(String::from_utf8_lossy(&got).lines().next().unwrap_or_default(), state);
    let (code, text) = match &a {
        None => ("404 Not Found", ""),
        Some(Ok(_)) => ("200 OK", tr("Done. You can close this page and go back to what you were doing.")),
        Some(Err(_)) => ("200 OK", tr("Not connected")),
    };
    let page = format!("<!doctype html><meta charset=utf-8><meta name=color-scheme content=\"dark light\"><title>Smooth</title><body style=\"font:18px 'Segoe UI',sans-serif;display:grid;place-items:center;height:90vh\"><p>{text}");
    let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}", page.len());
    a
}

pub fn sign_out(link: &Link, email: String) {
    let link = link.clone();
    // What is on its way knows the account.
    FETCHING.fetch_add(1, SeqCst);
    thread("google sign-out", move || {
        tokens().remove(&email);
        if let Some(a) = read().accounts.into_iter().find(|a| a.email == email) {
            change(|v| v.accounts.retain(|a| a.email != email));
            let _ = send(g::REVOKE, &g::form(&[("token", &a.refresh)]));
        }
        forget_copies();
        accounts(&link, &[]);
    });
}

/// `minutes` after midnight, or a whole day.
pub fn add(link: &Link, to: &Calendar, title: String, day: Date, minutes: Option<i64>) {
    let (link, to) = (link.clone(), to.clone());
    thread("google event", move || {
        let r = (|| {
            let v = read();
            let (Some(c), Some(a)) = (&v.client, v.accounts.iter().find(|a| a.email == to.account)) else { return Err(String::new()) };
            let token = access(c, a).map_err(|t| match t {
                Trouble::Revoked => tr("Sign in again").to_string(),
                Trouble::Other(e) => e,
            })?;
            let body = g::new_event(&title, day, minutes.map(|m| util::to_utc(day.at(m))));
            match web::ask(&g::add_url(&to.id), &format!("Authorization: Bearer {token}\r\nContent-Type: application/json; charset=utf-8"), Some(&body)) {
                Ok((200, _)) => Ok(()),
                Ok((code, t)) => Err(some(g::error(&t), code)),
                Err(e) => Err(e.message()),
            }
        })();
        tell(
            &link,
            match r {
                Ok(()) => News::Added,
                Err(e) => News::NotAdded(OwnEvent { title, start: day.at(minutes.unwrap_or(0)) }, e),
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_browser_is_heard_once() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap();
        let visit = move |line: &'static str| {
            std::thread::spawn(move || {
                let mut s = TcpStream::connect(at).unwrap();
                write!(s, "{line}\r\nHost: x\r\n\r\n").unwrap();
                let mut t = String::new();
                let _ = s.read_to_string(&mut t);
                t
            })
        };
        let v = visit("GET /?state=wrong&code=1 HTTP/1.1");
        assert_eq!(hear(door.accept().unwrap().0, "right"), None);
        assert!(v.join().unwrap().starts_with("HTTP/1.1 404"));
        let v = visit("GET /?state=right&code=abc HTTP/1.1");
        assert_eq!(hear(door.accept().unwrap().0, "right"), Some(Ok("abc".into())));
        assert!(v.join().unwrap().starts_with("HTTP/1.1 200"));
    }
}
