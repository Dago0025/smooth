//! What the agents of Claude and Antigravity are working on. Antigravity tells it by its hooks, which start Smooth for a moment; for every
//! other one it stands in the notes the agents keep about the projects, a folder with an `INDEX.md` and a `memory.md` for each.
use crate::agents::Phase;
use crate::config::Target;
use crate::date::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Nothing was heard for so long: whoever worked there has most likely gone without a word.
const SILENT: i64 = 30 * 60;
/// A command may take longer than that, and a note is only written at a milestone.
const PATIENT: i64 = 3 * 3600;
/// What is over stays on the list for half a day.
const KEPT: i64 = 12 * 3600;
/// Longer than this a first line is no title.
const TITLE: usize = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Who {
    Claude,
    Antigravity,
    #[default]
    Other,
}
impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Who::Claude => "Claude",
            Who::Antigravity => "Antigravity",
            Who::Other => "AI",
        }
    }
    /// Who is meant by what an agent calls itself: `Claude cloud`, `Google Antigravity`.
    pub fn of(words: &str) -> Who {
        let w = words.to_lowercase();
        if w.contains("antigravity") {
            Who::Antigravity
        } else if w.contains("claude") {
            Who::Claude
        } else {
            Who::Other
        }
    }
    /// Whose program a notification is from. Its name has to begin with theirs, as others may well write about them.
    pub fn speaks(app: &str, aumid: &str) -> Option<Who> {
        let starts = |w: &str| [app, aumid].iter().any(|t| t.trim().to_lowercase().starts_with(w));
        if starts("claude") || aumid.to_lowercase().starts_with("com.squirrel.claude") {
            Some(Who::Claude)
        } else if starts("antigravity") || aumid.to_lowercase().starts_with("google.antigravity") {
            Some(Who::Antigravity)
        } else {
            None
        }
    }
}

/// One piece of work, as it is shown. What is not known is empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub id: String,
    pub who: Who,
    pub title: String,
    pub project: String,
    pub phase: Phase,
    /// The third step of seven.
    pub step: Option<(u32, u32)>,
    /// How many tools it has used so far.
    pub tools: u32,
    /// The tool it is using, and since when.
    pub tool: Option<(String, i64)>,
    /// What comes next, or what it is waiting for.
    pub next: String,
    /// When it was last heard of, in UTC.
    pub at: i64,
    /// What tells one end from the next of the same conversation or project.
    pub run: String,
}

// What the hooks of Antigravity tell.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stand {
    #[default]
    Working,
    Done,
    Failed,
    /// By the user.
    Stopped,
}
/// A conversation, in a file of its own. Each hook brings it up to date.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub project: String,
    pub stand: Stand,
    pub tools: u32,
    pub tool: String,
    pub since: i64,
    pub at: i64,
    /// How many questions it has been asked.
    pub turns: u32,
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("").trim()
}
/// The conversation an event is about. Helpers count as the one they help.
pub fn about(event: &Value) -> Option<&str> {
    let id = Some(text(event, "rootConversationId")).filter(|i| !i.is_empty()).unwrap_or(text(event, "conversationId"));
    // It becomes the name of a file.
    (!id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then_some(id)
}
/// The first line that says something, without the marks a program puts around what was typed.
fn title(words: &str) -> String {
    let line = words.lines().map(str::trim).find(|l| !l.is_empty() && !(l.starts_with('<') && l.ends_with('>'))).unwrap_or("");
    let mut out: String = line.chars().take(TITLE).collect();
    if out.len() < line.len() {
        out = out.trim_end().to_string() + "…";
    }
    out
}
fn folder(path: &str) -> String {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

/// What is known after this event. `None`: nothing has begun yet.
pub fn hear(was: Option<Session>, event: &Value, now: i64) -> Option<Session> {
    let id = about(event)?;
    let what = text(event, "hookEventName");
    if was.is_none() && !matches!(what, "PreInvocation" | "PreToolUse" | "PostToolUse") {
        return was;
    }
    let helper = text(event, "conversationId") != id;
    let mut s = was.unwrap_or_else(|| Session { id: id.into(), ..Default::default() });
    let said = title(text(event, "lastUserInput"));
    if !helper && !said.is_empty() {
        s.title = said;
    }
    let dir = event.pointer("/workspacePaths/0").and_then(Value::as_str).unwrap_or(text(event, "cwd"));
    if !dir.is_empty() {
        s.project = folder(dir);
    }
    match what {
        "PreInvocation" if s.stand != Stand::Working => (s.stand, s.tools, s.tool, s.turns) = (Stand::Working, 0, String::new(), s.turns + 1),
        "PreInvocation" => s.tool.clear(),
        "PreToolUse" => {
            s.stand = Stand::Working;
            (s.tool, s.since) = (event.pointer("/toolCall/name").and_then(Value::as_str).unwrap_or("").replace('_', " "), now);
        }
        "PostToolUse" => {
            s.tools += 1;
            s.tool.clear();
        }
        "Stop" if !helper => {
            s.tool.clear();
            s.stand = match text(event, "terminationReason") {
                // Something goes on in the background, and it will be back.
                _ if event.get("fullyIdle").and_then(Value::as_bool) == Some(false) => Stand::Working,
                "USER_CANCELED" => Stand::Stopped,
                "ERROR" | "MAX_INVOCATIONS" | "MAX_FORCED_INVOCATIONS" | "MAX_TOKEN_BUDGET_EXCEEDED" => Stand::Failed,
                _ => Stand::Done,
            };
        }
        _ => {}
    }
    s.at = now;
    Some(s)
}
/// What the program wants to read for it to go on as if nobody had been asked.
pub fn answer(event: &Value) -> &'static str {
    if text(event, "hookEventName") == "Stop" {
        r#"{"decision":""}"#
    } else {
        "{}"
    }
}
/// How a conversation stands now. `None`: long over.
pub fn of_session(s: &Session, now: i64) -> Option<Work> {
    let quiet = now - s.at;
    let phase = match s.stand {
        Stand::Working if quiet > if s.tool.is_empty() { SILENT } else { PATIENT } => Phase::Idle,
        Stand::Working => Phase::Working,
        Stand::Done => Phase::Done,
        Stand::Failed => Phase::Failed,
        Stand::Stopped => Phase::Idle,
    };
    (quiet < KEPT).then(|| Work {
        id: format!("antigravity:{}", s.id),
        who: Who::Antigravity,
        title: s.title.clone(),
        project: s.project.clone(),
        phase,
        step: None,
        tools: s.tools,
        tool: (phase == Phase::Working && !s.tool.is_empty()).then(|| (s.tool.clone(), s.since)),
        next: String::new(),
        at: s.at,
        run: s.turns.to_string(),
    })
}

// The hooks themselves.

/// The name of ours among the hooks.
const OURS: &str = "smooth";

/// The hooks of Antigravity with ours among them, which run `command`. `None` if the file is not understood: better not to touch it then.
pub fn hooked(file: &str, command: &str) -> Option<String> {
    let mut all = hooks(file)?;
    let run = serde_json::json!({ "type": "command", "command": command, "timeout": 5 });
    let tools = serde_json::json!([{ "matcher": ".*", "hooks": [run] }]);
    all.insert(OURS.into(), serde_json::json!({ "PreInvocation": [run], "PreToolUse": tools, "PostToolUse": tools, "Stop": [run] }));
    written(all)
}
/// The same without ours; `None` as well if they are not there.
pub fn unhooked(file: &str) -> Option<String> {
    let mut all = hooks(file)?;
    all.shift_remove(OURS)?;
    written(all)
}
/// The command our hooks run.
pub fn hook(file: &str) -> Option<String> {
    Some(hooks(file)?.get(OURS)?.pointer("/Stop/0/command")?.as_str()?.to_string())
}
fn hooks(file: &str) -> Option<serde_json::Map<String, Value>> {
    let t = file.trim_start_matches('\u{feff}').trim();
    if t.is_empty() {
        return Some(Default::default());
    }
    match serde_json::from_str(t) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}
fn written(all: serde_json::Map<String, Value>) -> Option<String> {
    Some(serde_json::to_string_pretty(&Value::Object(all)).ok()? + "\n")
}

// The notes about the projects.

/// The sign for work that goes on.
const SIGN: char = '🚧';

/// The folders of the projects worth a look: those somebody works on, and those something was finished in today.
pub fn busy(index: &str, today: Date) -> Vec<String> {
    let today = today.key();
    let row = |l: &str| {
        let cells: Vec<&str> = l.trim().trim_matches('|').split('|').map(str::trim).collect();
        let [_, _, file, state, .., day] = cells[..] else { return None };
        let name = file.split('`').nth(1)?.strip_suffix("/memory.md")?;
        // It is put behind the folder of the notes, and must not lead out of it.
        let inside = !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.');
        (inside && (state.starts_with(SIGN) || day == today)).then(|| name.to_string())
    };
    index.lines().filter(|l| l.starts_with("| **")).filter_map(row).collect()
}

/// How a project stands by its notes. `utc` turns the time on the clock into the one in the list, `written` is when the file was.
pub fn of_notes(project: &str, notes: &str, now: i64, written: i64, utc: impl Fn(i64) -> i64) -> Option<Work> {
    let work = |who, title: &str, phase, next: &str, at| Work {
        id: format!("notes:{project}"),
        who,
        title: title.trim().into(),
        project: project.into(),
        phase,
        step: None,
        tools: 0,
        tool: None,
        next: next.trim().into(),
        at,
        run: title.trim().into(),
    };
    let head = notes.lines().take_while(|l| !l.starts_with("## "));
    if let Some(line) = head.filter_map(|l| l.strip_prefix("> **🚧 Lavoro in corso**:")).next() {
        // [2027-01-02 12:59 · Claude cloud] Title — passo: 3/7; fatto: …; prossimo: …
        let (when, rest) = line.trim().strip_prefix('[')?.split_once(']')?;
        let (when, who) = when.split_once('·').unwrap_or((when, ""));
        let (day, time) = when.trim().split_once(' ').unwrap_or((when.trim(), "0:0"));
        let (h, m) = time.split_once(':')?;
        let at = utc(Date::parse(day)?.at(h.trim().parse::<i64>().ok()? * 60 + m.trim().parse::<i64>().ok()?));
        let (title, more) = parts(rest);
        let part = |k: &str| more.iter().find(|p| p.0 == k).map_or("", |p| p.1);
        let phase = if now - at > PATIENT { Phase::Idle } else { Phase::Working };
        return Some(Work { step: step(part("passo")), ..work(Who::of(who), title, phase, part("prossimo"), at) });
    }
    // The newest thing that was done is the first of the list.
    let mut lines = notes.lines().skip_while(|l| !l.starts_with("### ["));
    let (day, title) = lines.next()?.strip_prefix("### [")?.split_once(']')?;
    let day = Date::parse(day)?;
    let (from, until) = (utc(day.at(0)), utc(day.add(1).at(0)));
    if !(from..until).contains(&now) {
        return None;
    }
    let (mut who, mut next) = ("", "");
    for l in lines.take_while(|l| !l.starts_with('#')) {
        let l = l.trim_start_matches(['-', ' ']);
        who = l.strip_prefix("**Agente**:").unwrap_or(who);
        next = l.strip_prefix("**Prossimi passi**:").unwrap_or(next);
    }
    // The day is all it says. The file was written then, unless somebody has changed something else in it since.
    Some(work(Who::of(who), title.trim_start_matches([' ', '-']), Phase::Done, next, written.clamp(from, now)))
}
const PARTS: [&str; 5] = ["passo", "fatto", "prossimo", "file", "motivo"];
/// The title, and what is behind it by name. A title may have dashes of its own, and what is behind it semicolons.
fn parts(line: &str) -> (&str, Vec<(&str, &str)>) {
    let named = |t: &'_ str| PARTS.into_iter().find(|p| t.strip_prefix(p).is_some_and(|r| r.starts_with(": ")));
    let Some(at) = line.match_indices(" — ").map(|m| m.0).find(|i| named(&line[i + " — ".len()..]).is_some()) else { return (line, vec![]) };
    let (mut rest, mut out) = (&line[at + " — ".len()..], vec![]);
    while let Some(k) = named(rest) {
        let value = &rest[k.len() + 2..];
        let end = value.match_indices("; ").map(|m| m.0).find(|i| named(&value[i + 2..]).is_some());
        out.push((k, &value[..end.unwrap_or(value.len())]));
        rest = end.map_or("", |i| &value[i + 2..]);
    }
    (&line[..at], out)
}
/// `3/7`
fn step(t: &str) -> Option<(u32, u32)> {
    let (a, b) = t.split_once('/')?;
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (1..=999).contains(&b).then_some((std::cmp::min(a, b), b))
}

// All of them together.

/// What needs the user first, then what goes on, then what has stopped, and last what is done; each with the newest first.
pub fn sort(all: &mut [Work]) {
    let rank = |p: Phase| match p {
        Phase::Question | Phase::Approval => 0,
        Phase::Working => 1,
        Phase::Failed => 2,
        Phase::Idle => 3,
        Phase::Done => 4,
    };
    all.sort_by(|a, b| rank(a.phase).cmp(&rank(b.phase)).then(b.at.cmp(&a.at)).then(a.id.cmp(&b.id)));
}
/// What was finished, kept until somebody has seen it: also over a restart, and over midnight, when it leaves the notes of the day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ended {
    pub unseen: Vec<End>,
    /// Those that were told already, the newest last.
    known: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct End {
    id: String,
    pub who: Who,
    title: String,
    project: String,
    next: String,
    run: String,
    at: i64,
    pub failed: bool,
}
impl End {
    pub fn is(&self, w: &Work) -> bool {
        self.id == w.id && self.run == w.run
    }
    fn work(&self) -> Work {
        Work {
            id: self.id.clone(),
            who: self.who,
            title: self.title.clone(),
            project: self.project.clone(),
            phase: if self.failed { Phase::Failed } else { Phase::Done },
            step: None,
            tools: 0,
            tool: None,
            next: self.next.clone(),
            at: self.at,
            run: self.run.clone(),
        }
    }
}
/// So many of them are known. What is forgotten is long off the list.
const KNOWN: usize = 300;
/// More that nobody has looked at are of no use.
const UNSEEN: usize = 20;
impl Ended {
    /// Compares with what is there `now`, and says what has ended since. `first`: nothing was ever kept, so none of it is news.
    pub fn look(&mut self, now: &[Work], first: bool) -> Vec<End> {
        let key = |w: &Work| format!("{}\n{}", w.id, w.run);
        let over: Vec<&Work> = now.iter().filter(|w| matches!(w.phase, Phase::Done | Phase::Failed)).collect();
        let news: Vec<&Work> = over.into_iter().filter(|w| !self.known.contains(&key(w))).collect();
        self.known.extend(news.iter().map(|w| key(w)));
        self.known.drain(..self.known.len().saturating_sub(KNOWN));
        // Somebody goes on with it, so they have seen how it ended.
        let on = |e: &End| now.iter().any(|w| w.id == e.id && (w.run != e.run || w.phase == Phase::Working));
        self.unseen.retain(|e| !on(e));
        if first {
            return vec![];
        }
        let end =
            |w: &&Work| End { id: w.id.clone(), who: w.who, title: w.title.clone(), project: w.project.clone(), next: w.next.clone(), run: w.run.clone(), at: w.at, failed: w.phase == Phase::Failed };
        let news: Vec<End> = news.iter().map(end).collect();
        self.unseen.extend(news.iter().cloned());
        self.unseen.drain(..self.unseen.len().saturating_sub(UNSEEN));
        news
    }
    /// The list with what would be missing there.
    pub fn with(all: &mut Vec<Work>, kept: &[End]) {
        let more: Vec<Work> = kept.iter().filter(|e| !all.iter().any(|w| w.id == e.id)).map(End::work).collect();
        all.extend(more);
        sort(all);
    }
}

// Asking for something.

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    /// Its folder on this computer, if it has one.
    pub dir: Option<String>,
}
/// All projects there are notes about.
pub fn projects(index: &str) -> Vec<Project> {
    let row = |l: &str| {
        let mut cells = l.trim().trim_matches('|').split('|').map(str::trim);
        let name = cells.next()?.strip_prefix("**")?.split_once("**")?.0.trim();
        let dir = cells.next()?.trim_matches('`').replace('/', "\\");
        let b = dir.as_bytes();
        let local = b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\";
        (!name.is_empty()).then(|| Project { name: name.into(), dir: local.then_some(dir) })
    };
    let mut all: Vec<Project> = index.lines().filter(|l| l.starts_with("| **")).filter_map(row).collect();
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}
/// Whether these words begin with the name, and what is behind it.
fn behind<'a>(words: &'a str, name: &str) -> Option<&'a str> {
    let (head, rest) = (words.get(..name.len())?, &words[name.len()..]);
    (head.eq_ignore_ascii_case(name) && !rest.starts_with(char::is_alphanumeric)).then_some(rest)
}
/// The names `@` can mean. None once one is there and followed by a space.
pub fn meant(text: &str, names: &[String]) -> Vec<String> {
    let Some((_, typed)) = crate::hours::mention(text) else { return vec![] };
    let whole = names.iter().any(|n| behind(typed, n).is_some_and(|r| !r.is_empty() && r.trim().is_empty()));
    if whole {
        vec![]
    } else {
        crate::hours::meant(text, names)
    }
}
/// The line with that name behind the `@`.
pub fn named(text: &str, name: &str) -> String {
    format!("{}@{name} ", crate::hours::mention(text).map_or(text, |m| m.0))
}
/// What to ask, and for which project: its name leaves the line and comes first, so that everybody understands it.
pub fn request<'p>(text: &str, all: &'p [Project]) -> (String, Option<&'p Project>) {
    let begins = |i: usize| !text[..i].ends_with(|c: char| !c.is_whitespace());
    let at = text.match_indices('@').map(|m| m.0).filter(|i| begins(*i));
    let found = at.filter_map(|i| {
        // "ENDLESS STAR" is not "ENDLESS".
        let p = all.iter().filter(|p| behind(&text[i + 1..], &p.name).is_some()).max_by_key(|p| p.name.len())?;
        Some((i, p))
    });
    let Some((i, p)) = found.into_iter().next() else { return (text.trim().into(), None) };
    let rest = format!("{} {}", text[..i].trim_end(), text[i + 1 + p.name.len()..].trim_start());
    let rest = rest.trim();
    (if rest.is_empty() { String::new() } else { format!("{}: {rest}", p.name) }, Some(p))
}
/// Windows cuts longer ones.
const LINK: usize = 26_000;
/// The address that opens the app of Claude with this in its field. It is sent there, by the user. `None`: there is no such address.
pub fn link(to: Target, words: &str, project: Option<&Project>) -> Option<String> {
    let q = crate::search::encode(words);
    let dir = project.and_then(|p| p.dir.as_deref()).map(crate::search::encode);
    let link = match (to, dir) {
        (Target::Antigravity, _) => return None,
        (Target::Claude, None) => format!("claude://claude.ai/new?q={q}"),
        (Target::Claude, Some(d)) => format!("claude://cowork/new?q={q}&folder={d}"),
        (Target::Code, None) => format!("claude://code/new?q={q}"),
        (Target::Code, Some(d)) => format!("claude://code/new?q={q}&folder={d}"),
    };
    (link.len() <= LINK).then_some(link)
}

/// What the bar says: how far the only one is, or else how many there are. Everybody can see the bar, so nothing of what it is about.
pub fn count(all: &[Work]) -> Option<String> {
    let on: Vec<&Work> = all.iter().filter(|w| w.phase == Phase::Working || w.phase.waits()).collect();
    match on[..] {
        [] => None,
        [Work { step: Some((a, b)), .. }] => Some(format!("{a}/{b}")),
        _ => Some(on.len().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(name: &str, more: Value) -> Value {
        let mut e = json!({ "hookEventName": name, "conversationId": "c-1", "rootConversationId": "c-1", "workspacePaths": ["C:\\Work\\My Site\\"], "lastUserInput": "<USER_REQUEST>\nFix the menu\nand more" });
        e.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        e
    }
    fn after(events: &[Value]) -> Option<Session> {
        events.iter().enumerate().fold(None, |s, (i, e)| hear(s, e, 100 + i as i64))
    }

    #[test]
    fn follows_a_conversation() {
        let tool = json!({ "toolCall": { "name": "run_command" } });
        let begun = [event("SessionStart", json!({})), event("PreInvocation", json!({})), event("PreToolUse", tool.clone())];
        assert_eq!(after(&begun[..1]), None, "it was only opened");
        let w = of_session(&after(&begun).unwrap(), 110).unwrap();
        assert_eq!((w.title.as_str(), w.project.as_str(), w.phase), ("Fix the menu", "My Site", Phase::Working));
        assert_eq!((w.tools, w.tool), (0, Some(("run command".into(), 102))));
        let more = |last: Value| after(&[&begun[..], &[event("PostToolUse", tool.clone()), last]].concat()).unwrap();
        let ends = |v: Value| more(event("Stop", v)).stand;
        assert_eq!(more(event("Stop", json!({ "fullyIdle": true }))).tools, 1);
        assert_eq!(ends(json!({ "fullyIdle": true, "terminationReason": "NO_TOOL_CALL" })), Stand::Done);
        assert_eq!(ends(json!({})), Stand::Done, "an older version does not say whether it is idle");
        assert_eq!(ends(json!({ "fullyIdle": false })), Stand::Working);
        assert_eq!(ends(json!({ "fullyIdle": true, "terminationReason": "USER_CANCELED" })), Stand::Stopped);
        assert_eq!(ends(json!({ "fullyIdle": true, "terminationReason": "ERROR" })), Stand::Failed);
        assert_eq!(ends(json!({ "conversationId": "helper", "fullyIdle": true })), Stand::Working, "only a helper has finished");
    }
    #[test]
    fn a_new_question_starts_again() {
        let done = Session { id: "c-1".into(), stand: Stand::Done, tools: 9, ..Default::default() };
        let s = hear(Some(done.clone()), &event("PreInvocation", json!({})), 5).unwrap();
        assert_eq!((s.stand, s.tools), (Stand::Working, 0));
        assert_eq!(hear(Some(done), &event("PostToolUse", json!({})), 5).unwrap().stand, Stand::Done, "something in the background was late");
    }
    #[test]
    fn nobody_works_forever() {
        let s = Session { id: "a".into(), at: 0, ..Default::default() };
        let phase = |s: &Session, now| of_session(s, now).map(|w| w.phase);
        assert_eq!((phase(&s, 60), phase(&s, SILENT + 1), phase(&s, KEPT + 1)), (Some(Phase::Working), Some(Phase::Idle), None));
        assert_eq!(phase(&Session { tool: "run command".into(), ..s }, SILENT + 1), Some(Phase::Working), "a long command");
    }
    #[test]
    fn a_name_of_a_file_is_only_that() {
        for bad in ["", "../x", "a/b", "c:x", "a b"] {
            assert_eq!(about(&json!({ "conversationId": bad })), None, "{bad}");
        }
        assert_eq!(hear(None, &json!({}), 0), None);
        assert_eq!(title(&"è".repeat(200)).chars().count(), TITLE + 1);
    }
    #[test]
    fn hooks_of_others_stay() {
        let other = r#"{"mine":{"Stop":[{"command":"beep"}]}}"#;
        let with = hooked(other, r"C:\Apps\smooth.exe --agent-hook").unwrap();
        assert_eq!(hook(&with).as_deref(), Some(r"C:\Apps\smooth.exe --agent-hook"));
        assert_eq!(hooked(&with, r"C:\Apps\smooth.exe --agent-hook").as_deref(), Some(&*with), "twice is once");
        let v = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        assert_eq!(v(&unhooked(&with).unwrap()), v(other));
        assert_eq!(unhooked(other), None);
        assert!(hooked("", "x").is_some() && hooked("[1]", "x").is_none() && hooked("{oops", "x").is_none());
    }

    const INDEX: &str = "| Progetto | Percorso | Memoria | Stato | Data |\n\
        | **ONE** | `C:\\one` | [`ONE/memory.md`](file:///C:/x/ONE/memory.md) | 🚧 Online | 2026-12-01 |\n\
        | **Two** | `C:\\two` | [`TWO B/memory.md`](file:///x) | Online | 2027-01-02 |\n\
        | **THREE** | — | [`THREE/memory.md`](file:///x) | Online | 2027-01-01 |\n\
        | **OUT** | — | [`../OUT/memory.md`](file:///x) | 🚧 | 2027-01-02 |\n";
    const DAY: Date = Date { y: 2027, m: 1, d: 2 };

    #[test]
    fn finds_what_is_worth_a_look() {
        assert_eq!(busy(INDEX, DAY), ["ONE", "TWO B"]);
        assert!(busy("| **", DAY).is_empty());
    }
    #[test]
    fn reads_what_somebody_works_on() {
        let notes = "# P\n> **🚧 Lavoro in corso**: [2027-01-02 12:30 · Claude cloud] Menu — and more — passo: 3/7; fatto: a; b; prossimo: The footer  \n## x\n### [2027-01-02] - Old\n";
        let at = |h: i64, m: i64| DAY.at(h * 60 + m);
        let w = of_notes("P", notes, at(13, 0), 0, |t| t).unwrap();
        assert_eq!((w.who, w.title.as_str(), w.step, w.next.as_str()), (Who::Claude, "Menu — and more", Some((3, 7)), "The footer"));
        assert_eq!((w.phase, w.at), (Phase::Working, at(12, 30)));
        assert_eq!(of_notes("P", notes, at(20, 0), 0, |t| t).unwrap().phase, Phase::Idle, "nobody has written for hours");
        assert_eq!(parts("Menu — left"), ("Menu — left", vec![]));
        assert_eq!((step("9/7"), step("x/7"), step("1/0"), step("")), (Some((7, 7)), None, None, None));
    }
    #[test]
    fn reads_what_was_done_today() {
        let notes = "# P\n## Log\n### [2027-01-02] - Menu\n- **Obiettivo**: x\n- **Prossimi passi**: Merge it\n- **Agente**: Google Antigravity\n\n### [2027-01-01] - Older\n- **Agente**: Claude\n";
        let (noon, later) = (DAY.at(720), DAY.at(800));
        let w = of_notes("P", notes, later, noon, |t| t).unwrap();
        assert_eq!((w.who, w.title.as_str(), w.phase, w.next.as_str(), w.at), (Who::Antigravity, "Menu", Phase::Done, "Merge it", noon));
        assert_eq!(of_notes("P", notes, DAY.add(1).at(5), noon, |t| t), None, "that was yesterday");
        assert_eq!(of_notes("P", "nothing", later, noon, |t| t), None);
    }
    fn work(id: &str, run: &str, phase: Phase) -> Work {
        Work { id: id.into(), who: Who::Claude, title: run.into(), project: "P".into(), phase, step: None, tools: 0, tool: None, next: String::new(), at: 0, run: run.into() }
    }
    #[test]
    fn tells_what_has_ended_once() {
        let ids = |v: Vec<End>| v.into_iter().map(|e| e.id).collect::<Vec<_>>();
        let mut e = Ended::default();
        let was = [work("a", "1", Phase::Working), work("b", "1", Phase::Done), work("c", "1", Phase::Done)];
        assert!(e.look(&was, true).is_empty(), "there from before");
        let now = [work("a", "1", Phase::Done), work("b", "1", Phase::Done), work("c", "2", Phase::Failed), work("d", "1", Phase::Working)];
        assert_eq!(ids(e.look(&now, false)), ["a", "c"]);
        assert!(e.look(&now, false).is_empty());
        // As after a restart.
        let mut e: Ended = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert!(e.look(&now, false).is_empty());
        assert_eq!(e.unseen.iter().map(|x| x.failed).collect::<Vec<_>>(), [false, true]);
        let mut all = vec![work("d", "1", Phase::Working)];
        Ended::with(&mut all, &e.unseen);
        assert_eq!(all.iter().map(|w| (w.id.as_str(), w.phase)).collect::<Vec<_>>(), [("d", Phase::Working), ("c", Phase::Failed), ("a", Phase::Done)], "it is yesterday's by now");
        e.look(&[work("a", "2", Phase::Working)], false);
        assert_eq!(e.unseen.len(), 1, "somebody goes on with it");
    }
    #[test]
    fn says_how_many_or_how_far() {
        let (a, b) = (work("a", "1", Phase::Working), work("b", "1", Phase::Done));
        assert_eq!((count(&[a.clone(), b.clone()]), count(std::slice::from_ref(&b))), (Some("1".into()), None));
        assert_eq!(count(&[Work { step: Some((3, 7)), ..a }, b]).as_deref(), Some("3/7"));
    }
    #[test]
    fn finds_the_project_in_a_request() {
        let index = "| **ENDLESS** | `C:/Mods/Endless` | x | x | x |\n| **ENDLESS STAR** | `c:\\Star` | x | x | x |\n| **TV** (Philips) | `(nessuna cartella locale)` | x | x | x |\n| **SMOOTH** | `https://x/y` | x | x | x |\n";
        let all = projects(index);
        assert_eq!(
            all.iter().map(|p| (p.name.as_str(), p.dir.as_deref())).collect::<Vec<_>>(),
            [("ENDLESS", Some(r"C:\Mods\Endless")), ("ENDLESS STAR", Some(r"c:\Star")), ("SMOOTH", None), ("TV", None)]
        );
        let ask = |t: &str| {
            let (words, p) = request(t, &all);
            (words, p.map(|p| p.name.clone()))
        };
        assert_eq!(ask("@endless star fix the map"), ("ENDLESS STAR: fix the map".into(), Some("ENDLESS STAR".into())));
        assert_eq!(ask("fix the map in @ENDLESS, please"), ("ENDLESS: fix the map in , please".into(), Some("ENDLESS".into())));
        assert_eq!(ask("write to a@tv and @nobody"), ("write to a@tv and @nobody".into(), None));
        assert_eq!(ask("@TV").0, "", "nothing is asked");
        let names: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
        assert_eq!(meant("fix @endl", &names), ["ENDLESS", "ENDLESS STAR"]);
        assert!(meant("@ENDLESS ", &names).is_empty() && meant("@SMOOTH fix", &names).is_empty());
        assert_eq!(meant("@endless s", &names), ["ENDLESS STAR"]);
        assert_eq!(named("fix @endl", "ENDLESS"), "fix @ENDLESS ");
        let to = |t, i: usize| link(t, "a & b", Some(&all[i])).unwrap_or_default();
        assert_eq!(to(Target::Claude, 1), "claude://cowork/new?q=a%20%26%20b&folder=c%3A%5CStar");
        assert_eq!((to(Target::Claude, 2), to(Target::Code, 2)), ("claude://claude.ai/new?q=a%20%26%20b".into(), "claude://code/new?q=a%20%26%20b".into()));
        assert_eq!((to(Target::Antigravity, 1), link(Target::Claude, &"è".repeat(9000), None)), (String::new(), None));
    }
    #[test]
    fn knows_whose_notification_it_is() {
        assert_eq!(Who::speaks("Claude", "Claude_pzs8sxrjxfjjc!Claude"), Some(Who::Claude));
        assert_eq!(Who::speaks("Antigravity", ""), Some(Who::Antigravity));
        assert_eq!(Who::speaks("Mail", "mail"), None);
    }
}
