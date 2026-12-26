//! Google Calendar: what is sent there and what the answers mean. Whoever fetches them lives in `shell/google.rs`.
//!
//! Signing in follows RFC 8252: the browser asks the user, and sends a code to an address on this computer that only
//! exists for that moment. PKCE makes the code useless to anybody else.
use crate::color::Color;
use crate::date::{Date, DAY};
use crate::ics::{meeting, Event};
use crate::search::encode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TOKEN: &str = "https://oauth2.googleapis.com/token";
pub const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
/// Where a client of one's own is made.
pub const CONSOLE: &str = "https://console.cloud.google.com/auth/clients";
const API: &str = "https://www.googleapis.com/calendar/v3";
/// Events may be read and added; of the calendars only the list.
const SCOPES: &str = "https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/calendar.calendarlist.readonly";

/// How the program introduces itself to Google. Everybody makes their own, so no quota and no trust is shared.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    pub secret: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    pub refresh: String,
}
/// What has to stay secret. It is written encrypted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vault {
    pub client: Option<Client>,
    pub accounts: Vec<Account>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub color: Option<Color>,
    /// New events can go there.
    pub writable: bool,
    pub primary: bool,
    /// Whether Google itself shows it.
    pub selected: bool,
    pub account: String,
}

/// What the interface knows about the connection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// There is a client to sign in with.
    pub ready: bool,
    /// The browser is open and has the word.
    pub waiting: bool,
    /// The accounts, and those that have to sign in again.
    pub accounts: Vec<(String, bool)>,
    pub calendars: Vec<Calendar>,
}

/// The file Google gives for a client of the kind “Desktop app”. Others cannot send the code back to this computer.
pub fn client(json: &str) -> Option<Client> {
    let v: Value = serde_json::from_str(json).ok()?;
    let v = v.get("installed")?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    text("client_id").filter(|i| i.ends_with(".apps.googleusercontent.com")).map(|id| Client { id, secret: text("client_secret").unwrap_or_default() })
}

/// Base 64 the way addresses need it, without the padding.
pub fn base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3)
        .flat_map(|c| {
            let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
            (0..=c.len()).map(move |i| L[(n >> (18 - 6 * i)) as usize & 63] as char)
        })
        .collect()
}

pub fn consent(c: &Client, back: &str, state: &str, challenge: &str) -> String {
    let q = form(&[
        ("client_id", &c.id),
        ("redirect_uri", back),
        ("response_type", "code"),
        ("scope", SCOPES),
        ("access_type", "offline"),
        // Without this a second sign-in brings no lasting permission; and the user can choose who signs in.
        ("prompt", "consent select_account"),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
    ]);
    format!("https://accounts.google.com/o/oauth2/v2/auth?{q}")
}
pub fn form(v: &[(&str, &str)]) -> String {
    v.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(x)) => {
                out.push(x);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (x, _) => out.push(x),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// The first line of what the browser sends back: the code, or why there is none. `None` for anything that is
/// not the answer to our question.
pub fn answer(line: &str, state: &str) -> Option<Result<String, String>> {
    let query = line.strip_prefix("GET /?")?.split(' ').next()?;
    let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| decode(p.1));
    if state.is_empty() || get("state")? != state {
        return None;
    }
    get("code").map(Ok).or_else(|| get("error").map(Err))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub access: String,
    /// Only after signing in.
    pub refresh: Option<String>,
    /// Seconds.
    pub lasts: i64,
}
pub fn token(json: &str) -> Option<Token> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Some(Token { access: text("access_token")?, refresh: text("refresh_token"), lasts: v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600) })
}
/// What went wrong, in the words of Google.
pub fn error(json: &str) -> String {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let e = v.get("error");
    let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
    text(v.get("error_description")).or_else(|| text(e.and_then(|e| e.get("message")))).or_else(|| text(e)).unwrap_or_default()
}
/// The permission is gone: taken back, or too old.
pub fn revoked(json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|v| v.get("error").and_then(Value::as_str) == Some("invalid_grant"))
}

fn next(url: String, page: &str) -> String {
    if page.is_empty() {
        url
    } else {
        format!("{url}&pageToken={}", encode(page))
    }
}
pub fn page(json: &Value) -> Option<String> {
    json.get("nextPageToken").and_then(Value::as_str).map(str::to_string)
}
pub fn list_url(page: &str) -> String {
    next(format!("{API}/users/me/calendarList?maxResults=250"), page)
}
/// Everything from `lo` to `hi`, repetitions one by one.
pub fn events_url(calendar: &str, lo: Date, hi: Date, page: &str) -> String {
    let fields = "nextPageToken,items(status,summary,location,description,htmlLink,hangoutLink,eventType,start,end,attendees(self,responseStatus),conferenceData(entryPoints(entryPointType,uri)))";
    let q = form(&[
        ("singleEvents", "true"),
        ("maxResults", "2500"),
        ("maxAttendees", "1"),
        ("timeMin", &format!("{}T00:00:00Z", lo.key())),
        ("timeMax", &format!("{}T00:00:00Z", hi.key())),
        ("fields", fields),
    ]);
    next(format!("{API}/calendars/{}/events?{q}", encode(calendar)), page)
}
pub fn add_url(calendar: &str) -> String {
    format!("{API}/calendars/{}/events", encode(calendar))
}

pub fn calendars(json: &Value, account: &str) -> Vec<Calendar> {
    let read = |c: &Value| {
        let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default();
        let flag = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
        let name = [text("summaryOverride"), text("summary"), text("id")].into_iter().find(|s| !s.is_empty())?;
        Some(Calendar {
            id: text("id").to_string(),
            name: name.into(),
            color: Color::parse(text("backgroundColor")),
            writable: ["owner", "writer"].contains(&text("accessRole")),
            primary: flag("primary"),
            selected: flag("selected"),
            account: account.into(),
        })
    };
    json.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(read).filter(|c| !c.id.is_empty()).collect()
}

/// The events of one page. What was cancelled or declined is none.
pub fn events(json: &Value, of: &Calendar, to_local: &dyn Fn(i64) -> i64) -> Vec<Event> {
    let read = |e: &Value| {
        let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or_default();
        let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
        let is = |v: &Value, k: &str, s: &str| v.get(k).and_then(Value::as_str) == Some(s);
        let declined = list(e.get("attendees")).iter().any(|a| a.get("self").and_then(Value::as_bool) == Some(true) && is(a, "responseStatus", "declined"));
        // Where somebody works that day is not something to go to.
        if text("status") == "cancelled" || text("eventType") == "workingLocation" || declined {
            return None;
        }
        let at = |k: &str| -> Option<(i64, bool)> {
            let v = e.get(k)?;
            match v.get("date").and_then(Value::as_str) {
                Some(d) => Some((Date::parse(d)?.at(0), true)),
                None => Some((to_local(crate::usage::moment(v.get("dateTime")?)?), false)),
            }
        };
        let (start, all_day) = at("start")?;
        let end = at("end").map_or(start, |e| e.0).max(if all_day { start + DAY } else { start });
        let video = list(e.get("conferenceData").and_then(|c| c.get("entryPoints"))).iter().find(|p| is(p, "entryPointType", "video")).and_then(|p| p.get("uri")?.as_str().map(str::to_string));
        let meet = Some(text("hangoutLink").to_string()).filter(|m| !m.is_empty()).or(video).filter(|m| m.starts_with("https://"));
        let place = text("location");
        let link = text("htmlLink");
        Some(Event {
            title: text("summary").trim().into(),
            // An address of a meeting is a button, not a place.
            place: if meeting(place).is_some() { String::new() } else { place.replace('\n', ", ") },
            start,
            end,
            all_day,
            color: of.color,
            // Somebody may be signed in with several accounts in the browser.
            link: if link.starts_with("https://") { format!("{link}{}authuser={}", if link.contains('?') { "&" } else { "?" }, encode(&of.account)) } else { String::new() },
            meet: meet.or_else(|| meeting(place)).or_else(|| meeting(text("description"))).unwrap_or_default(),
        })
    };
    json.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(read).collect()
}

/// A new event: an hour from `utc`, or the whole of a day.
pub fn new_event(title: &str, day: Date, utc: Option<i64>) -> String {
    let at = |t: i64| {
        let s = t.rem_euclid(DAY);
        json!({ "dateTime": format!("{}T{:02}:{:02}:{:02}Z", Date::of(t).key(), s / 3600, s / 60 % 60, s % 60) })
    };
    let (start, end) = match utc {
        Some(t) => (at(t), at(t + 3600)),
        None => (json!({ "date": day.key() }), json!({ "date": day.add(1).key() })),
    };
    json!({ "summary": title, "start": start, "end": end }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of() -> Calendar {
        Calendar { id: "me@example.com".into(), color: Color::parse("#7986cb"), account: "me@example.com".into(), ..Default::default() }
    }
    #[test]
    fn letters_for_addresses() {
        // RFC 4648 and the example of RFC 7636.
        for (a, b) in [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
        assert_eq!(base64(&[3, 236, 255, 224, 193]), "A-z_4ME");
    }
    #[test]
    fn a_client_of_the_right_kind() {
        let id = "1-a.apps.googleusercontent.com";
        assert_eq!(client(&format!(r#"{{"installed":{{"client_id":"{id}","client_secret":"s"}}}}"#)), Some(Client { id: id.into(), secret: "s".into() }));
        assert_eq!(client(&format!(r#"{{"web":{{"client_id":"{id}","client_secret":"s"}}}}"#)), None);
        assert_eq!(client(r#"{"installed":{"client_id":"x"}}"#), None);
        assert_eq!(client("nonsense"), None);
    }
    #[test]
    fn only_the_answer_to_our_question_counts() {
        assert_eq!(answer("GET /?state=abc&code=4%2F0A-b&scope=x HTTP/1.1", "abc"), Some(Ok("4/0A-b".into())));
        assert_eq!(answer("GET /?error=access_denied&state=abc HTTP/1.1", "abc"), Some(Err("access_denied".into())));
        for bad in ["GET /?state=other&code=1 HTTP/1.1", "GET /?code=1 HTTP/1.1", "GET /favicon.ico HTTP/1.1", "POST /?state=abc&code=1 HTTP/1.1", ""] {
            assert_eq!(answer(bad, "abc"), None, "{bad}");
        }
        assert_eq!(answer("GET /?state=&code=1 HTTP/1.1", ""), None);
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(decode("%€"), "%€");
        let url = consent(&Client { id: "i".into(), secret: "hidden".into() }, "http://127.0.0.1:5", "st", "ch");
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5&") && url.contains("code_challenge=ch&code_challenge_method=S256&state=st") && !url.contains("hidden"));
    }
    #[test]
    fn permissions() {
        assert_eq!(token(r#"{"access_token":"a","expires_in":3599,"refresh_token":"r"}"#), Some(Token { access: "a".into(), refresh: Some("r".into()), lasts: 3599 }));
        assert!(token(r#"{"error":"invalid_grant"}"#).is_none());
        assert!(revoked(r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#) && !revoked(r#"{"error":{"code":500}}"#));
        assert_eq!(error(r#"{"error":{"code":403,"message":"API has not been used"}}"#), "API has not been used");
        assert_eq!(error(r#"{"error":"invalid_grant","error_description":"Too old"}"#), "Too old");
        assert_eq!(error("<html>"), "");
    }
    #[test]
    fn the_calendars_of_an_account() {
        let v = json!({"items": [
            {"id": "me@example.com", "summary": "me@example.com", "summaryOverride": "Work", "primary": true, "selected": true, "accessRole": "owner", "backgroundColor": "#9fe1e7"},
            {"id": "it.holiday@group.v.calendar.google.com", "summary": "Holidays", "accessRole": "reader"},
            {"summary": "nameless"}
        ]});
        let c = calendars(&v, "me@example.com");
        assert_eq!(c.iter().map(|c| (c.name.as_str(), c.writable, c.primary, c.selected)).collect::<Vec<_>>(), [("Work", true, true, true), ("Holidays", false, false, false)]);
        assert_eq!(c[0].color, Color::parse("#9fe1e7"));
    }
    #[test]
    fn events_of_every_kind() {
        let v = json!({"items": [
            {"summary": "Call", "location": "Room 1", "htmlLink": "https://www.google.com/calendar/event?eid=x", "hangoutLink": "https://meet.google.com/abc-defg-hij",
             "start": {"dateTime": "2026-12-28T10:00:00+01:00"}, "end": {"dateTime": "2026-12-28T10:30:00+01:00"}},
            {"summary": "Trip", "start": {"date": "2026-12-30"}, "end": {"date": "2027-01-02"}},
            {"summary": "Zoom", "location": "https://us02web.zoom.us/j/123?pwd=1", "start": {"dateTime": "2026-12-28T09:00:00Z"}, "end": {"dateTime": "2026-12-28T10:00:00Z"}},
            {"summary": "No", "start": {"date": "2026-12-30"}, "attendees": [{"self": true, "responseStatus": "declined"}]},
            {"summary": "Gone", "status": "cancelled", "start": {"date": "2026-12-30"}},
            {"summary": "Office", "eventType": "workingLocation", "start": {"date": "2026-12-30"}},
            {"summary": "No start"}
        ]});
        let e = events(&v, &of(), &|u| u + 3600);
        assert_eq!(e.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Call", "Trip", "Zoom"]);
        assert_eq!((e[0].start, e[0].end), (Date::new(2026, 12, 28).at(600), Date::new(2026, 12, 28).at(630)));
        assert_eq!((e[0].meet.as_str(), e[0].place.as_str(), e[0].color), ("https://meet.google.com/abc-defg-hij", "Room 1", of().color));
        assert_eq!(e[0].link, "https://www.google.com/calendar/event?eid=x&authuser=me%40example.com");
        assert_eq!((e[1].start, e[1].end, e[1].all_day), (Date::new(2026, 12, 30).at(0), Date::new(2027, 1, 2).at(0), true));
        assert_eq!((e[2].meet.as_str(), e[2].place.as_str()), ("https://us02web.zoom.us/j/123?pwd=1", ""));
    }
    #[test]
    fn new_ones() {
        let d = Date::new(2026, 12, 31);
        assert_eq!(new_event("A \"b\"", d, None), r#"{"summary":"A \"b\"","start":{"date":"2026-12-31"},"end":{"date":"2027-01-01"}}"#);
        assert_eq!(new_event("x", d, Some(d.at(23 * 60 + 30))), r#"{"summary":"x","start":{"dateTime":"2026-12-31T23:30:00Z"},"end":{"dateTime":"2027-01-01T00:30:00Z"}}"#);
    }
}
