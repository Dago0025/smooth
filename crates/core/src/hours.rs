//! What somebody worked on and for how long: written down in one line, added up for a timesheet. Times are seconds of local
//! time, as on the clock.
use crate::date::{clock, minutes, Date};
use crate::i18n::{capital, decimal_comma, tr, weekday};
use crate::quickadd;
use serde::{Deserialize, Serialize};

/// After so long without anybody at the computer the work was over when they left.
const AWAY: i64 = 2 * 3600;
/// Shorter than this it was a slip.
const LEAST: i64 = 60;
/// How long the past is kept, in days.
const KEPT: i64 = 400;
/// Where a day begins if only a length is known.
const MORNING: i64 = 9 * 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    /// For whom, or on what account. Empty: not said yet.
    pub client: String,
    pub note: String,
    pub start: i64,
    /// Of what still runs: when somebody was last seen at the computer.
    pub end: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub running: Option<Work>,
    pub done: Vec<Work>,
}

/// One of the things in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Running,
    Done(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Nothing is said: from now on.
    Open,
    /// Minutes after midnight; it still goes on.
    Since(i64),
    /// Seconds.
    For(i64),
    Between(i64, i64),
}

/// A line as it was understood.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub client: String,
    pub note: String,
    pub when: When,
}

/// Why a line was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It does not say what was done.
    What,
    /// On a day that is over it has to say how long, and nothing goes on since a time to come.
    Time,
}

/// `9`, `9:30`, `9.30`: minutes after midnight, and whether the minutes were written.
fn hour(t: &str) -> Option<(i64, bool)> {
    let (h, m) = t.split_once([':', '.']).map_or((t, None), |(h, m)| (h, Some(m)));
    let number = |s: &str, most: i64| s.parse::<i64>().ok().filter(|n| s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()) && *n < most);
    let more = match m {
        Some(m) => number(m, 60).filter(|_| m.len() == 2)?,
        None => 0,
    };
    Some((number(h, 24)? * 60 + more, m.is_some()))
}
fn between(a: &str, b: &str, sure: bool) -> Option<When> {
    let ((a, x), (b, y)) = (hour(a)?, hour(b)?);
    // "phase 2-3" is not the middle of the night.
    (a < b && (sure || x || y || a >= 6 * 60)).then_some(When::Between(a, b))
}
/// `45m`, `1h 30m`, `1h30`, `1,5 ore`; a number without a unit could be anything.
fn length(t: &str) -> Option<i64> {
    let short = || {
        let (h, m) = t.split_once(['h', 'H'])?;
        let number = |s: &str| s.parse::<i64>().ok().filter(|_| s.bytes().all(|b| b.is_ascii_digit()));
        Some(number(h)? * 3600 + number(m).filter(|n| m.len() == 2 && *n < 60)? * 60)
    };
    let long = || quickadd::duration(t).filter(|_| t.chars().any(char::is_alphabetic));
    short().or_else(long).filter(|s| (LEAST..=86_400).contains(s))
}
/// What all of these words say together, if it is a time.
fn time(words: &[&str]) -> Option<When> {
    let from = |w: &str| ["dalle", "since", "from", "od"].contains(&w.to_lowercase().as_str());
    let to = |w: &str| ["-", "alle", "to", "till", "until", "do"].contains(&w.to_lowercase().as_str());
    let words: Vec<&str> = words.iter().map(|w| w.trim_end_matches(',')).collect();
    match words[..] {
        [f, a, t, b] if from(f) && to(t) => between(a, b, true),
        [a, t, b] if t == "-" => between(a, b, false),
        [f, a] if from(f) => match a.split_once('-') {
            Some((a, b)) => between(a, b, true),
            None => hour(a).map(|h| When::Since(h.0)),
        },
        [one] if one.contains('-') => one.split_once('-').and_then(|(a, b)| between(a, b, false)),
        _ => None,
    }
    .or_else(|| length(&words.join(" ")).map(When::For))
}

/// `Rossi: call about the site 45m`. The time stands at the end, at the beginning, or right after the client. Before the colon is whose work it is; one of
/// the `known` needs no colon.
pub fn parse(text: &str, known: &[String]) -> Line {
    let text = text.replace(['–', '—'], "-");
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let mut when = When::Open;
    for n in (1..=words.len().min(4)).rev() {
        let (last, first) = (words.len() - n, n);
        if let Some(t) = time(&words[last..]) {
            (when, _) = (t, words.truncate(last));
            break;
        }
        if let Some(t) = time(&words[..first]) {
            (when, _) = (t, words.drain(..first));
            break;
        }
    }
    let rest = words.join(" ");
    let rest = rest.trim_matches([',', ' ']);
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let line = |client: &str, note: &str| {
        let client = known.iter().find(|k| same(k, client)).map_or(client, |k| k);
        let mut words: Vec<&str> = note.trim_start_matches([',', '-', ' ']).split(' ').collect();
        let mut when = when;
        // "Rossi: from 9:30 call"
        if let Some((n, t)) = (1..=words.len().min(4)).rev().filter(|_| when == When::Open).find_map(|n| Some((n, time(&words[..n])?))) {
            when = t;
            words.drain(..n);
        }
        Line { client: client.to_string(), note: words.join(" ").trim_start_matches([',', '-', ' ']).to_string(), when }
    };
    if let Some((client, note)) = rest.split_once(':').filter(|(c, n)| !c.trim().is_empty() && !n.starts_with("//") && !n.starts_with(|c: char| c.is_ascii_digit())) {
        return line(client.trim(), note.trim());
    }
    match known.iter().filter_map(|k| Some((k, after(rest, k)?))).max_by_key(|k| k.0.len()) {
        Some((k, note)) => line(k, note),
        None => line("", rest),
    }
}
/// What follows this name, if the text begins with it as a whole.
fn after<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let end = text.char_indices().map(|c| c.0).chain([text.len()]).nth(name.chars().count())?;
    let (head, rest) = text.split_at(end);
    (!name.is_empty() && head.to_lowercase() == name.to_lowercase() && !rest.starts_with(char::is_alphanumeric)).then(|| rest.trim_start())
}

/// The names to offer next to what has been typed so far: those that begin like it, or simply the first ones.
pub fn offer<'k>(text: &str, known: &'k [String], most: usize) -> Vec<&'k String> {
    let Line { client, note, .. } = parse(text, known);
    if !client.is_empty() {
        return vec![];
    }
    let first = note.split(' ').next().unwrap_or("").to_lowercase();
    let fits: Vec<_> = known.iter().filter(|k| begins(k, &first)).take(most).collect();
    if fits.is_empty() {
        known.iter().take(most).collect()
    } else {
        fits
    }
}
fn begins(name: &str, typed: &str) -> bool {
    !typed.is_empty() && name.to_lowercase().split(' ').any(|w| w.starts_with(typed))
}
/// The line with this name chosen for it. What was typed of the name goes. `true`: there is more in it than the name.
pub fn choose(text: &str, name: &str) -> (String, bool) {
    let text = text.trim();
    let (first, rest) = text.split_once(' ').unwrap_or((text, ""));
    let rest = if begins(name, &first.to_lowercase()) { rest } else { text };
    (format!("{name}: {}", rest.trim_start()), !rest.trim().is_empty())
}

impl Work {
    pub fn secs(&self) -> i64 {
        (self.end - self.start).max(0)
    }
    /// The line that would say this.
    pub fn line(&self, runs: bool) -> String {
        let at = |t: i64| clock(minutes(t), true);
        let time = match runs {
            true => tr("from {}").replace("{}", &at(self.start)),
            false if Date::of(self.start) == Date::of(self.end) && minutes(self.start) < minutes(self.end) => format!("{}-{}", at(self.start), at(self.end)),
            // Over midnight, or within one minute. Without a time it stays what it is.
            false => String::new(),
        };
        let client = if self.client.is_empty() { String::new() } else { format!("{}:", self.client) };
        [client, self.note.clone(), time].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

impl Log {
    /// Takes a line: as something new on that day, or in place of something that is there.
    pub fn take(&mut self, line: Line, over: Option<Which>, day: Date, now: i64) -> Result<(), Problem> {
        let was = over.and_then(|w| self.get(w)).cloned();
        if line.client.is_empty() && line.note.is_empty() {
            return Err(Problem::What);
        }
        let Line { client, note, when } = line;
        let make = |start, end| Work { client: client.clone(), note: note.clone(), start, end };
        let day = was.as_ref().map_or(day, |w| Date::of(w.start));
        let today = day == Date::of(now);
        // `Err`: it goes on, since then.
        let new = match (when, &was) {
            (When::Between(a, b), _) => Ok(make(day.at(a), day.at(b))),
            (When::For(s), Some(w)) => Ok(make(w.start, w.start + s)),
            (When::For(s), None) if today => Ok(make(now - s, now)),
            (When::For(s), None) => {
                let last = self.done.iter().filter(|w| Date::of(w.start) == day).map(|w| w.end).max();
                let start = last.unwrap_or(day.at(MORNING)).min(day.add(1).at(0) - s).max(day.at(0));
                Ok(make(start, start + s))
            }
            (When::Open, Some(w)) if over == Some(Which::Running) => Err(w.start),
            (When::Open, Some(w)) => Ok(make(w.start, w.end)),
            (When::Since(m), Some(w)) if over != Some(Which::Running) && day.at(m) < w.end => Ok(make(day.at(m), w.end)),
            (When::Since(m), _) if today && day.at(m) <= now => Err(day.at(m)),
            (When::Open, None) if today => Err(now),
            _ => return Err(Problem::Time),
        };
        match over.filter(|_| was.is_some()) {
            Some(Which::Running) => self.running = None,
            Some(Which::Done(i)) => drop(self.done.remove(i)),
            None => {}
        }
        match new {
            Ok(w) => self.done.push(w),
            Err(start) => {
                // One thing at a time: what ran until now ends where this begins. If this began even before it, nothing is taken away.
                let end = if self.running.as_ref().is_some_and(|r| r.start < start) { start } else { now };
                self.stop(end);
                self.running = Some(make(start, now));
            }
        }
        self.done.sort_by_key(|w| w.start);
        self.done.retain(|w| w.start > now - KEPT * 86_400);
        Ok(())
    }
    pub fn get(&self, w: Which) -> Option<&Work> {
        match w {
            Which::Running => self.running.as_ref(),
            Which::Done(i) => self.done.get(i),
        }
    }
    /// The same once more, from now on.
    pub fn again(&mut self, w: Which, now: i64) {
        let Some(Work { client, note, .. }) = self.get(w).cloned() else { return };
        let _ = self.take(Line { client, note, when: When::Open }, None, Date::of(now), now);
    }
    pub fn stop(&mut self, at: i64) {
        if let Some(w) = self.running.take().map(|w| Work { end: at, ..w }).filter(|w| w.secs() >= LEAST) {
            self.done.push(w);
            self.done.sort_by_key(|w| w.start);
        }
    }
    pub fn delete(&mut self, w: Which) {
        match w {
            Which::Running => self.running = None,
            Which::Done(i) if i < self.done.len() => drop(self.done.remove(i)),
            Which::Done(_) => {}
        }
    }
    /// Somebody is at the computer. If nobody was for long, or it was off, what ran ended back then: gives that moment.
    pub fn seen(&mut self, now: i64) -> Option<i64> {
        let last = self.running.as_ref()?.end;
        if now - last > AWAY {
            self.stop(last);
            return Some(last);
        }
        self.running.as_mut()?.end = now.max(last);
        None
    }
    /// Everything of these days, the last first. What runs lasts until now.
    pub fn list(&self, from: Date, days: i64, now: i64) -> Vec<(Which, Work)> {
        let within = from.at(0)..from.add(days).at(0);
        let running = self.running.iter().map(|w| (Which::Running, Work { end: now.max(w.start), ..w.clone() }));
        let done = self.done.iter().enumerate().rev().map(|(i, w)| (Which::Done(i), w.clone()));
        running.chain(done).filter(|w| within.contains(&w.1.start)).collect()
    }
    pub fn total(&self, from: Date, days: i64, now: i64) -> i64 {
        self.list(from, days, now).iter().map(|w| w.1.secs()).sum()
    }
    /// Whose work there has been, the last first, and then those from the settings.
    pub fn known(&self, listed: &[String]) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        let used = self.running.iter().chain(self.done.iter().rev()).map(|w| &w.client);
        for c in used.chain(listed).filter(|c| !c.is_empty()) {
            if !v.iter().any(|x| x.to_lowercase() == c.to_lowercase()) {
                v.push(c.clone());
            }
        }
        v
    }
    /// The rows of a timesheet: one for each day and client, in that order, with the time in steps of so many minutes.
    pub fn sheet(&self, from: Date, days: i64, step: i64, now: i64) -> Vec<Row> {
        let mut rows: Vec<Row> = vec![];
        for (_, w) in self.list(from, days, now).into_iter().rev() {
            let day = Date::of(w.start);
            let i = rows.iter().position(|r| r.day == day && r.client == w.client).unwrap_or_else(|| {
                rows.push(Row { day, client: w.client.clone(), secs: 0, notes: vec![] });
                rows.len() - 1
            });
            rows[i].secs += w.secs();
            if !w.note.is_empty() && !rows[i].notes.contains(&w.note) {
                rows[i].notes.push(w.note);
            }
        }
        rows.iter_mut().for_each(|r| r.secs = stepped(r.secs, step));
        rows.sort_by(|a, b| a.day.cmp(&b.day).then_with(|| a.client.to_lowercase().cmp(&b.client.to_lowercase())));
        rows
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub day: Date,
    pub client: String,
    pub secs: i64,
    pub notes: Vec<String>,
}
/// To the nearest step, but never nothing.
fn stepped(secs: i64, step: i64) -> i64 {
    let step = step.max(1) * 60;
    ((secs + step / 2) / step).max(1) * step
}

/// The rows as they are pasted into a table: day, its name, client, hours, a column for ticking off, what was done.
pub fn table(rows: &[Row]) -> String {
    let line = |r: &Row| {
        let hours = format!("{:.2}", r.secs as f64 / 3600.0);
        let hours = if decimal_comma() { hours.replace('.', ",") } else { hours };
        let client = if r.client.is_empty() { tr("To be assigned").to_uppercase() } else { r.client.clone() };
        [r.day.key(), capital(weekday(r.day.weekday())), client, hours, String::new(), r.notes.join("; ")].join("\t")
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day() -> Date {
        Date::new(2026, 12, 29) // Tuesday
    }
    fn at(h: i64, m: i64) -> i64 {
        day().at(h * 60 + m)
    }
    fn names() -> Vec<String> {
        ["Rossi", "Rossi Parma", "Blue Harbour"].map(String::from).to_vec()
    }
    fn say(log: &mut Log, text: &str, now: i64) -> Result<(), Problem> {
        let l = parse(text, &log.known(&names()));
        log.take(l, None, Date::of(now), now)
    }
    #[test]
    fn understands_a_line() {
        let p = |s: &str| {
            let l = parse(s, &names());
            (l.client, l.note, l.when)
        };
        let is = |c: &str, n: &str, w| (c.to_string(), n.to_string(), w);
        assert_eq!(p("Rossi: call"), is("Rossi", "call", When::Open));
        assert_eq!(p("rossi call about the site 45m"), is("Rossi", "call about the site", When::For(2700)));
        assert_eq!(p("ROSSI PARMA, call 1h 30m"), is("Rossi Parma", "call", When::For(5400)), "the longest name");
        assert_eq!(p("New one: first talk 1h30"), is("New one", "first talk", When::For(5400)));
        assert_eq!(p("45 min blue harbour"), is("Blue Harbour", "", When::For(2700)));
        assert_eq!(p("1.5h Rossi - tests"), is("Rossi", "tests", When::For(5400)));
        assert_eq!(p("Rossini call"), is("", "Rossini call", When::Open), "somebody else");
        for s in ["9-10:30", "9:00–10:30", "9.00 - 10.30", "dalle 9 alle 10:30", "from 9 to 10.30", "dalle 9-10:30"] {
            assert_eq!(p(&format!("Rossi: call {s}")), is("Rossi", "call", When::Between(540, 630)), "{s}");
            assert_eq!(p(&format!("{s} Rossi: call")), is("Rossi", "call", When::Between(540, 630)), "{s}");
        }
        assert_eq!(p("Rossi call dalle 9:30"), is("Rossi", "call", When::Since(570)));
        for s in ["Rossi: dalle 12:54 new site", "Rossi dalle 12:54 new site", "Rossi: dalle 12:54, new site"] {
            assert_eq!(p(s), is("Rossi", "new site", When::Since(774)), "{s}");
        }
        assert_eq!((p("Rossi: 45m call"), p("Rossi 9-10 call")), (is("Rossi", "call", When::For(2700)), is("Rossi", "call", When::Between(540, 600))));
        assert_eq!(p("14-15"), is("", "", When::Between(840, 900)));
    }
    #[test]
    fn leaves_what_is_no_time() {
        for s in ["phase 2-3", "ticket 25", "10-9", "version 1.2-1.5", "25-26", "from home", "call at 9:30", "page 9:75", "0m", "https://example.com/a"] {
            assert_eq!(parse(s, &names()), Line { client: String::new(), note: s.into(), when: When::Open }, "{s}");
        }
        assert_eq!(parse("Rossi: è già finito", &["È".into()]).note, "è già finito");
        assert_eq!(parse("è pronto", &["È".into()]).client, "È");
    }
    #[test]
    fn one_thing_at_a_time() {
        let mut l = Log::default();
        say(&mut l, "Rossi: call", at(9, 0)).unwrap();
        say(&mut l, "Blue Harbour: site", at(10, 0)).unwrap();
        assert_eq!((l.done.len(), l.done[0].secs(), l.running.as_ref().unwrap().client.as_str()), (1, 3600, "Blue Harbour"));
        // It began earlier, so the other one ended earlier.
        say(&mut l, "Rossi: mail dalle 10:30", at(11, 0)).unwrap();
        assert_eq!((l.done[1].end, l.running.as_ref().unwrap().start), (at(10, 30), at(10, 30)));
        // Something short in between does not end it.
        say(&mut l, "Blue Harbour: call 10m", at(11, 30)).unwrap();
        assert!(l.running.is_some());
        l.stop(at(12, 0));
        assert_eq!((l.running.clone(), l.done.len()), (None, 4));
        l.again(Which::Done(0), at(14, 0));
        assert_eq!(l.running.as_ref().map(|w| (w.client.as_str(), w.note.as_str(), w.start)), Some(("Rossi", "call", at(14, 0))));
        l.stop(at(14, 0) + 20);
        assert_eq!(l.done.len(), 4, "a slip leaves nothing");
    }
    #[test]
    fn what_began_before_the_other_takes_nothing_away() {
        let mut l = Log::default();
        say(&mut l, "Rossi: call", at(9, 0)).unwrap();
        say(&mut l, "Blue Harbour: site dalle 8:30", at(9, 30)).unwrap();
        assert_eq!((l.done[0].end, l.running.as_ref().unwrap().start), (at(9, 30), at(8, 30)));
    }
    #[test]
    fn another_day_needs_a_length() {
        let (mut l, now, before) = (Log::default(), at(10, 0), day().add(-1));
        let mut put = |s: &str| l.take(parse(s, &names()), None, before, now);
        assert_eq!((put("Rossi: call"), put("Rossi: call dalle 9"), put("45m")), (Err(Problem::Time), Err(Problem::Time), Err(Problem::What)));
        assert_eq!((put("Rossi: call 2h"), put("Rossi: mail 30m"), put("Rossi: site 14-15")), (Ok(()), Ok(()), Ok(())));
        assert_eq!(l.done.iter().map(|w| (minutes(w.start), minutes(w.end))).collect::<Vec<_>>(), [(540, 660), (660, 690), (840, 900)]);
        assert_eq!(l.total(before, 1, now), 3 * 3600 + 1800);
        assert_eq!(say(&mut l, "Rossi: call dalle 11", now), Err(Problem::Time), "that is yet to come");
    }
    #[test]
    fn a_line_can_be_put_right() {
        let mut l = Log::default();
        say(&mut l, "call with somebody 9-10", at(12, 0)).unwrap();
        say(&mut l, "Rossi: site", at(12, 0)).unwrap();
        let text = l.done[0].line(false);
        assert_eq!((text.as_str(), l.running.as_ref().unwrap().line(true).as_str()), ("call with somebody 9:00-10:00", "Rossi: site from 12:00"));
        let mut fix = |s: &str, w| l.take(parse(s, &names()), Some(w), day(), at(13, 0)).map(|_| l.clone());
        let after = fix("Rossi: call", Which::Done(0)).unwrap();
        assert_eq!((after.done[0].client.as_str(), after.done[0].secs()), ("Rossi", 3600), "the time stays");
        assert_eq!(fix("Rossi: call 30m", Which::Done(0)).unwrap().done[0].end, at(9, 30));
        assert_eq!(fix("Rossi: call dalle 8", Which::Done(0)).unwrap().done[0].start, at(8, 0));
        let after = fix("Blue Harbour: site from 11:45", Which::Running).unwrap();
        assert_eq!((after.done.len(), after.running.unwrap().start), (1, at(11, 45)));
        let after = fix("Blue Harbour: site 11:45-12:30", Which::Running).unwrap();
        assert_eq!((after.done.len(), after.running), (2, None));
        // Every line says again what it came from.
        for (w, x) in after.done.iter().map(|w| (w, parse(&w.line(false), &names()))) {
            assert_eq!((&x.client, &x.note, x.when), (&w.client, &w.note, When::Between(minutes(w.start), minutes(w.end))));
        }
    }
    #[test]
    fn nobody_works_through_the_night_unseen() {
        let mut l = Log::default();
        assert_eq!(l.seen(at(9, 0)), None);
        say(&mut l, "Rossi: call", at(17, 0)).unwrap();
        assert_eq!((l.seen(at(18, 0)), l.seen(at(19, 10))), (None, None), "a long dinner");
        assert_eq!(l.seen(at(24 + 8, 0)), Some(at(19, 10)));
        assert_eq!((l.running.clone(), l.done[0].end), (None, at(19, 10)));
    }
    #[test]
    fn a_sheet_for_the_week() {
        let mut l = Log::default();
        for (d, s) in [
            (-1, "Rossi: call 9-9:50"),
            (0, "Rossi: call 9-9:40"),
            (0, "blue harbour: site 10-12"),
            (0, "Rossi: mail 14:00-14:05"),
            (0, "Rossi: call 15:00-15:05"),
            (0, "lunch talk 13:00-13:03"),
            (7, "Rossi: later 9-10"),
        ] {
            l.take(parse(s, &names()), None, day().add(d), at(18, 0)).unwrap();
        }
        let monday = day().week_start(true);
        let rows = l.sheet(monday, 7, 15, at(18, 0));
        let short: Vec<_> = rows.iter().map(|r| (r.day.d, r.client.as_str(), r.secs / 60, r.notes.join("+"))).collect();
        assert_eq!(short, [(28, "Rossi", 45, "call".into()), (29, "", 15, "lunch talk".into()), (29, "Blue Harbour", 120, "site".into()), (29, "Rossi", 45, "call+mail".to_string())]);
        assert_eq!(l.sheet(day(), 1, 1, at(18, 0))[2].secs, 50 * 60);
        assert_eq!(table(&rows[..2]), "2026-12-28\tMonday\tRossi\t0.75\t\tcall\r\n2026-12-29\tTuesday\tTO BE ASSIGNED\t0.25\t\tlunch talk");
    }
    #[test]
    fn names_are_offered() {
        let known = names();
        let o = |s: &str| offer(s, &known, 2).into_iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!((o(""), o("har"), o("ros call"), o("something")), (vec!["Rossi", "Rossi Parma"], vec!["Blue Harbour"], vec!["Rossi", "Rossi Parma"], vec!["Rossi", "Rossi Parma"]));
        assert!(o("Rossi: call").is_empty() && o("Anna: x").is_empty());
        assert_eq!(choose("har call 45m", "Blue Harbour"), ("Blue Harbour: call 45m".into(), true));
        assert_eq!((choose("har", "Blue Harbour"), choose("", "Rossi")), (("Blue Harbour: ".into(), false), ("Rossi: ".into(), false)));
        assert_eq!(choose("call 45m", "Rossi"), ("Rossi: call 45m".into(), true));
        let mut l = Log::default();
        say(&mut l, "Anna: talk 10m", at(12, 0)).unwrap();
        say(&mut l, "rossi parma: talk 5m", at(12, 0)).unwrap();
        assert_eq!(l.known(&known), ["Rossi Parma", "Anna", "Rossi", "Blue Harbour"]);
    }
}
