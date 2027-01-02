//! Where what the agents do comes from: a file for each conversation of Antigravity, which its hooks write, and the notes about the projects.
//! Both folders are watched, so nothing is asked for while nobody works.
use crate::app::{file, App, Tick};
use crate::jobs::{self, Link, Msg};
use crate::state::{Field, Tab, To, What};
use crate::views::topic;
use smooth_core::agents::Phase;
use smooth_core::config::{Config, Target, Works};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::i18n::{pair, tr};
use smooth_core::store::{self, write_atomic};
use smooth_core::works::{self as w, Ended, Project, Session, Who, Work};
use smooth_platform::files::{watch, Watch};
use smooth_platform::util;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Antigravity starts us with this, and tells on the standard input what has happened.
pub const HOOK: &str = "--agent-hook";
/// Connects everything at once, from a terminal.
pub const CONNECT: &str = "--agents";

/// Who keeps an eye on the two folders.
#[derive(Default)]
pub struct Desk {
    watches: Vec<Watch>,
    /// What had ended before was read.
    ready: bool,
}

fn sessions() -> PathBuf {
    file("agents")
}
/// What was finished, and whether anybody has seen it.
fn ended() -> PathBuf {
    file("ended.json")
}
fn index(notes: &str) -> PathBuf {
    Path::new(notes).join("INDEX.md")
}

/// A hook has started us. Antigravity waits for the answer, so nothing else happens here.
pub fn hook() {
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let event = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    // First, so that it can go on.
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{}", w::answer(&event)).and_then(|()| out.flush());
    let Some(id) = w::about(&event) else { return };
    let dir = sessions();
    let _ = std::fs::create_dir_all(&dir);
    // Helpers work side by side, and each of their hooks is a program of its own.
    let turn = std::fs::File::options().create(true).append(true).open(dir.join("turn"));
    let _turn = turn.and_then(|f| f.lock().map(|()| f));
    let to = dir.join(format!("{id}.json"));
    let was: Option<Session> = std::fs::read_to_string(&to).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(Ok(text)) = w::hear(was, &event, util::now()).map(|s| serde_json::to_string(&s)) {
        let _ = write_atomic(&to, text.as_bytes());
    }
}

fn hooks_file() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r".gemini\config\hooks.json")
}
fn read_hooks() -> Result<String, String> {
    match std::fs::read_to_string(hooks_file()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        t => Ok(t.unwrap_or_default()),
    }
}
/// Whether Antigravity tells this copy of Smooth, or another one that is still there.
pub fn hooked() -> bool {
    let program = |c: String| Some(c.split_once(HOOK)?.0.trim().trim_matches('"').to_string());
    read_hooks().ok().and_then(|t| w::hook(&t)).and_then(program).is_some_and(|p| Path::new(&p).is_file())
}
/// Called only when the user asks for it. The hooks of others stay, and the file as it was before is kept beside it.
pub fn connect() -> Result<(), String> {
    let to = hooks_file();
    if !to.ancestors().nth(2).is_some_and(Path::is_dir) {
        return Err(tr("Antigravity was not found on this computer").into());
    }
    // Without spaces, as what is in quotes goes through another program first.
    let path = util::short_path(&crate::install::lasting());
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    let text = w::hooked(&read_hooks()?, &format!("{path} {HOOK}")).ok_or_else(|| pair(tr("This file cannot be read"), to.display()))?;
    let before = to.with_extension("json.before-smooth");
    if to.exists() && !before.exists() {
        std::fs::copy(&to, &before).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(sessions()).and_then(|()| write_atomic(&to, text.as_bytes())).map_err(|e| e.to_string())
}
pub fn disconnect() -> Result<(), String> {
    let _ = std::fs::remove_dir_all(sessions());
    match w::unhooked(&read_hooks()?) {
        Some(t) => write_atomic(&hooks_file(), t.as_bytes()).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}
/// From a terminal: what Antigravity does, and the notes in `folder` if one is named. A running copy takes the settings over.
pub fn set_up(folder: &str) -> Result<String, String> {
    let to = file("config.toml");
    let mut cfg = Config::load(&to);
    let mut said = vec![];
    if !folder.is_empty() {
        if !index(folder).is_file() {
            return Err(pair(tr("There is no INDEX.md in this folder"), folder));
        }
        cfg.works.notes = folder.trim_end_matches('\\').into();
        said.push(pair(tr("Notes about the projects"), folder));
    }
    let done = connect();
    cfg.works.antigravity = done.is_ok();
    said.push(pair("Antigravity", done.map_or_else(|e| e, |()| tr("Connected").into())));
    cfg.works.tab = true;
    cfg.save(&to).map_err(|e| e.to_string())?;
    Ok(said.join("\n"))
}

fn read(cfg: &Works) -> (Vec<Work>, Vec<Project>) {
    let now = util::now();
    let (mut all, mut projects) = (vec![], vec![]);
    if cfg.antigravity {
        for f in std::fs::read_dir(sessions()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            let Some(s) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Session>(&t).ok()) else { continue };
            match w::of_session(&s, now) {
                Some(w) => all.push(w),
                None => drop(std::fs::remove_file(f)),
            }
        }
    }
    if !cfg.notes.is_empty() {
        let today = Date::of(util::to_local(now));
        let index = std::fs::read_to_string(index(&cfg.notes)).unwrap_or_default();
        projects = w::projects(&index);
        for name in w::busy(&index, today) {
            let f = Path::new(&cfg.notes).join(&name).join("memory.md");
            let written = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64));
            all.extend(std::fs::read_to_string(&f).ok().and_then(|t| w::of_notes(&name, &t, now, written.unwrap_or(now), util::to_utc)));
        }
    }
    w::sort(&mut all);
    (all, projects)
}
fn look(link: &Link, cfg: &Works) {
    let (link, cfg, turn) = (link.clone(), cfg.clone(), jobs::WORKS.next());
    util::thread("works", move || {
        let (all, projects) = read(&cfg);
        link.send(Msg::Works(turn, all, projects))
    });
}

impl App {
    /// From now on, or after the settings have changed.
    pub fn watch_works(&mut self) {
        self.desk = Desk::default();
        let cfg = &self.st.cfg.works;
        let dirs = [(cfg.tab && cfg.antigravity).then(sessions), (cfg.tab && !cfg.notes.is_empty()).then(|| cfg.notes.clone().into())];
        for d in dirs.into_iter().flatten() {
            let link = self.link.clone();
            self.desk.watches.extend(watch(&d, move || link.send(Msg::MoreWorks)));
        }
        self.after(Tick::Works, 0);
    }
    pub fn look_at_works(&mut self) {
        if self.st.cfg.works.tab {
            look(&self.link, &self.st.cfg.works);
        } else if !self.st.works.is_empty() || !self.st.ended.unseen.is_empty() {
            jobs::WORKS.next();
            self.st.works.clear();
            self.st.ended.unseen.clear();
            self.dirty |= topic::PILL | topic::NOTES;
        }
    }
    /// A minute has passed. Who works may have fallen silent, and what was done yesterday leaves the list.
    pub fn works_age(&mut self, other_day: bool) {
        if !self.st.works.is_empty() && (other_day || self.st.works.iter().any(|w| w.phase == Phase::Working)) {
            self.after(Tick::Works, 0);
        }
    }
    pub fn works(&mut self, mut now: Vec<Work>, projects: Vec<Project>) {
        self.st.projects = projects;
        let first = !self.desk.ready && !ended().is_file();
        if !self.desk.ready {
            (self.desk.ready, self.st.ended) = (true, store::load(&ended()));
        }
        let was = self.st.ended.clone();
        let news = self.st.ended.look(&now, first);
        if !self.st.cfg.works.tell {
            self.st.ended.unseen.clear();
        }
        // Whoever has the list before them sees it there.
        if self.panel() == Some(&What::Home) && self.st.tab == Tab::Agents {
            self.st.fresh.append(&mut self.st.ended.unseen);
        }
        if was != self.st.ended || first {
            let _ = store::save(&ended(), &self.st.ended);
        }
        Ended::with(&mut now, &[&self.st.ended.unseen[..], &self.st.fresh[..]].concat());
        if was == self.st.ended && now == self.st.works {
            return;
        }
        self.st.works = now;
        self.dirty |= topic::PILL | topic::NOTES;
        let Some(e) = news.iter().max_by_key(|e| e.failed).filter(|_| self.st.cfg.works.tell && !self.quiet()) else { return };
        // Not what it was about: everybody can see the bar.
        self.say(e.who.name(), crate::views::bar::doing(if e.failed { Phase::Failed } else { Phase::Done }));
        if let Some(t) = &mut self.st.toast {
            t.to = To::Works;
        }
    }
    /// The panel or another tab was opened. If it is the one for the agents, what has ended is seen.
    pub fn works_seen(&mut self) {
        if self.panel() != Some(&What::Home) || self.st.tab != Tab::Agents || !self.st.cfg.works.tab {
            return;
        }
        // Marked as new for as long as it is open.
        self.st.fresh = std::mem::take(&mut self.st.ended.unseen);
        if !self.st.fresh.is_empty() {
            let _ = store::save(&ended(), &self.st.ended);
            self.dirty |= topic::PILL | topic::NOTES;
        }
    }

    /// Hands on what is in the field. Claude has addresses for it; there it waits in the field of the app until it is sent.
    /// Antigravity has none, so it goes through the clipboard.
    pub fn ask(&mut self, text: &str) {
        let (words, project) = w::request(text, &self.st.projects);
        if words.is_empty() {
            return;
        }
        let to = self.st.cfg.works.to;
        let who = if to == Target::Antigravity { Who::Antigravity } else { Who::Claude };
        let link = w::link(to, &words, project);
        let app = self.st.app_behind(who).map(|a| a.id.clone());
        let done = match (&link, &app) {
            (Some(l), _) => util::open(l),
            (None, Some(_)) => self.copy(&words),
            (None, None) => false,
        };
        if !done {
            return self.say(tr("That did not work"), &tr("{} was not found on this computer").replace("{}", who.name()));
        }
        self.st.drafts.remove(&Field::Ask);
        self.close(false);
        if let (None, Some(id)) = (link, app) {
            self.show(&id);
            self.say(who.name(), tr("Copied. Paste it there with Ctrl+V"));
        }
    }
    /// This is the project meant by `@` and what follows it.
    pub fn ask_for(&mut self, name: &str) {
        let line = w::named(self.st.draft(Field::Ask), name);
        self.set_field(Some(Field::Ask));
        self.st.drafts.insert(Field::Ask, TextBox { long: true, ..TextBox::new(&line) });
        self.st.named = 0;
        self.dirty |= topic::EDIT;
    }

    pub fn antigravity(&mut self, on: bool) {
        match if on { connect() } else { disconnect() } {
            Ok(()) => {
                if on {
                    self.say("Antigravity", tr("Connected. What it does shows from its next answer on."));
                }
                self.set(|c| c.works.antigravity = on);
            }
            Err(e) => self.say(tr("That did not work"), &e),
        }
        self.st.hooked = hooked();
        self.dirty |= topic::VIEW;
    }
    /// The folder with the notes, as it was typed or pasted.
    pub fn notes_in(&mut self, text: &str) -> bool {
        // Explorer copies paths in quotes.
        let dir = text.trim().trim_matches('"').trim_end_matches('\\').to_string();
        let fine = index(&dir).is_file() && Path::new(&dir).is_absolute();
        if fine {
            self.set(|c| c.works.notes = dir);
        } else if !dir.is_empty() {
            self.say(tr("There is no INDEX.md in this folder"), &dir);
        }
        fine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As if they had been told by the two sources.
    #[test]
    fn both_sources_are_read() {
        let dir = std::env::temp_dir().join(format!("smooth-works-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("SITE")).unwrap();
        let now = util::local_now();
        let (day, clock) = (Date::of(now).key(), smooth_core::date::clock(smooth_core::date::minutes(now), true));
        std::fs::write(dir.join("INDEX.md"), format!("| **SITE** | `x` | [`SITE/memory.md`](file:///x) | 🚧 Online | {day} |\n")).unwrap();
        std::fs::write(dir.join(r"SITE").join("memory.md"), format!("# S\n> **🚧 Lavoro in corso**: [{day} {clock} · Claude cloud] Menu — passo: 2/5\n")).unwrap();
        let (all, projects) = read(&Works { notes: dir.to_string_lossy().into(), antigravity: false, ..Default::default() });
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((all.len(), projects.len()), (1, 1));
        assert_eq!((all[0].who, all[0].step, all[0].phase), (Who::Claude, Some((2, 5)), Phase::Working));
        assert!((util::now() - all[0].at).abs() < 120, "the time on the clock here");
    }
}
