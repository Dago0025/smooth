//! The tasks of Google, which its calendar shows but its calendar files leave out. A small script in the user's own
//! account hands them over; this knows what it is told and what it answers.
use crate::date::Date;
use crate::store::Todo;
use serde_json::{json, Value};

/// What the user puts into Google Apps Script.
pub const SCRIPT: &str = include_str!("google-tasks.gs");
/// A new project there.
pub const CREATE: &str = "https://script.google.com/create";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub list: String,
    /// The name of the list.
    pub name: String,
    pub title: String,
    /// Google tells the day, never the time.
    pub due: Option<Date>,
    pub done: bool,
    pub link: String,
}

/// What the interface knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tasks {
    pub linked: bool,
    /// Something has arrived, now or in an earlier run.
    pub known: bool,
    pub list: Vec<Task>,
    pub problem: Option<String>,
}

/// The address of a deployment. The one for testing ends in `/dev` and only works in the browser.
pub fn address(text: &str) -> Option<String> {
    let t = text.trim();
    let path = t.strip_prefix("https://script.google.com/")?.strip_suffix("/exec")?;
    (path.contains("macros/") && !path.contains(char::is_whitespace)).then(|| t.to_string())
}

pub fn read(answer: &str) -> Result<Vec<Task>, Option<String>> {
    // A page instead of an answer means that Google wants somebody to sign in, or that there is no such script.
    let v: Value = serde_json::from_str(answer).map_err(|_| None)?;
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        return Err(Some(e.into()));
    }
    let one = |t: &Value| {
        let text = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_string();
        Some(Task {
            id: Some(text("id")).filter(|i| !i.is_empty())?,
            list: text("list"),
            name: text("name"),
            title: text("title"),
            due: Date::parse(&text("due")),
            done: t.get("done").and_then(Value::as_bool).unwrap_or(false),
            link: Some(text("link")).filter(|l| l.starts_with("https://")).unwrap_or_default(),
        })
    };
    Ok(v.get("tasks").and_then(Value::as_array).ok_or(None)?.iter().filter_map(one).collect())
}

pub fn tick(t: &Task, done: bool) -> String {
    json!({ "do": "tick", "list": t.list, "id": t.id, "done": done }).to_string()
}
/// To-dos of this computer that go to Google. What is late is for today: nobody planned it for the past.
pub fn add(todos: &[Todo], today: Date) -> String {
    let items: Vec<Value> = todos.iter().map(|t| json!({ "key": t.key, "title": t.text, "due": t.day.max(today).key() })).collect();
    json!({ "do": "add", "items": items }).to_string()
}

/// What there is to do now: late, today, without a day; and what was finished today. The late ones come first.
pub fn now(all: &[Task], today: Date) -> Vec<&Task> {
    let mut v: Vec<&Task> = all.iter().filter(|t| t.due.is_none_or(|d| d <= today)).collect();
    v.sort_by_key(|t| (t.done, t.due.is_none(), t.due));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        let a = "https://script.google.com/macros/s/AKfy_x-1/exec";
        assert_eq!(address(&format!(" {a}\n")).as_deref(), Some(a));
        assert!(address("https://script.google.com/a/macros/example.com/s/x/exec").is_some());
        for bad in
            ["https://script.google.com/macros/s/x/dev", "http://script.google.com/macros/s/x/exec", "https://script.google.com.example.com/macros/s/x/exec", "https://script.google.com/home/exec", ""]
        {
            assert_eq!(address(bad), None, "{bad}");
        }
    }
    #[test]
    fn answers() {
        let t = read(r#"{"tasks":[{"id":"a","list":"l","name":"Work","title":"Call","due":"2026-12-26T00:00:00.000Z","done":false,"link":"https://tasks.google.com/task/a"},{"id":"b","title":"x","due":"","done":true,"link":"javascript:1"},{"title":"no id"}]}"#).unwrap();
        assert_eq!((t.len(), t[0].due, t[0].link.as_str()), (2, Some(Date::new(2026, 12, 26)), "https://tasks.google.com/task/a"));
        assert_eq!((t[1].due, t[1].done, t[1].link.as_str()), (None, true, ""));
        assert_eq!(read(r#"{"error":"Tasks is not defined"}"#), Err(Some("Tasks is not defined".into())));
        assert_eq!((read("<!doctype html>"), read("{}")), (Err(None), Err(None)));
    }
    #[test]
    fn what_is_to_do_now() {
        let d = Date::new(2026, 12, 26);
        let t = |id: &str, due: Option<i64>, done| Task { id: id.into(), due: due.map(|n| d.add(n)), done, ..Default::default() };
        let all = [t("none", None, false), t("today", Some(0), false), t("later", Some(1), false), t("done", Some(0), true), t("late", Some(-3), false)];
        assert_eq!(now(&all, d).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["late", "today", "none", "done"]);
    }
    #[test]
    fn asking() {
        let d = Date::new(2026, 12, 26);
        let todo = |text: &str, n| Todo { text: text.into(), done: false, day: d.add(n), key: "k".into() };
        assert_eq!(add(&[todo("a \"b\"", -5), todo("c", 2)], d), r#"{"do":"add","items":[{"key":"k","title":"a \"b\"","due":"2026-12-26"},{"key":"k","title":"c","due":"2026-12-28"}]}"#);
        assert_eq!(tick(&Task { id: "i".into(), list: "l".into(), ..Default::default() }, true), r#"{"do":"tick","list":"l","id":"i","done":true}"#);
        assert!(["doGet", "doPost", "'tick'", "'add'"].iter().all(|w| SCRIPT.contains(w)));
    }
}
