//! The log of what is being worked on: what a click or a line does to it. What a line means is decided in `core/hours.rs`.
use crate::acts::At;
use crate::app::{file, App, Tick};
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Config;
use smooth_core::date::minutes;
use smooth_core::edit::TextBox;
use smooth_core::hours::{self, Problem, Which};
use smooth_core::i18n::{plural, tr};
use smooth_platform::util;

/// Not touched for so many seconds, the computer is on its own.
const ALONE: u32 = 300;

/// A list of clients put next to the settings goes into them, once.
pub fn take_list(cfg: &mut Config) {
    let list = file("clients.txt");
    let Ok(text) = std::fs::read_to_string(&list) else { return };
    cfg.hours.clients.extend(hours::names(&text));
    cfg.repair();
    if cfg.save(&file("config.toml")).is_ok() {
        let _ = std::fs::remove_file(list);
    }
}

impl App {
    /// The home panel at one of its tabs; if that is what is on show, it closes. `true`: it is open now.
    pub fn show_tab(&mut self, t: Tab, at: At) -> bool {
        let there = self.is_open(&What::Home, at.monitor) && !self.soft;
        if there && self.st.tab == t && !self.st.whole_day {
            self.close(true);
            return false;
        }
        (self.st.tab, self.st.whole_day) = (t, false);
        self.open(What::Home, Some(at.monitor), None);
        true
    }
    pub fn show_hours(&mut self, at: At) {
        if self.show_tab(Tab::Hours, at) {
            self.set_field(Some(Field::Work));
        }
    }
    fn hours_changed(&mut self) {
        self.unsaved.hours = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    /// What is in the field now, with the caret at the end.
    fn write_work(&mut self, text: &str) {
        self.set_field(Some(Field::Work));
        self.st.drafts.insert(Field::Work, TextBox::new(text));
        self.dirty |= topic::EDIT;
    }
    pub fn forget_line(&mut self) {
        self.st.fixing = None;
        self.st.drafts.insert(Field::Work, TextBox::default());
        self.dirty |= topic::EDIT | topic::LISTS;
    }

    /// The line in the field counts.
    pub fn take_line(&mut self) {
        let text = self.st.draft(Field::Work).trim().to_string();
        if text.is_empty() {
            return;
        }
        let now = util::local_now();
        let line = hours::parse(&text, &self.st.clients());
        match self.st.log.take(line, self.st.fixing, self.st.day, now) {
            Ok(()) => {
                self.st.now = now;
                self.forget_line();
                self.hours_changed();
            }
            Err(Problem::What) => self.say(tr("What was it?"), tr("As in “@client call 45m”")),
            Err(Problem::Time) => self.say(tr("When was it?"), tr("Add how long, as in 45m or 9-10:30")),
        }
    }
    /// This is the one meant by `@` and what follows it.
    pub fn work_for(&mut self, name: &str) {
        let line = hours::named(self.st.draft(Field::Work), name);
        self.write_work(&line);
        self.st.named = 0;
    }
    /// Another one of the names on offer.
    pub fn next_name(&mut self, up: bool) {
        let n = self.st.names().len().max(1);
        self.st.named = (self.st.named + if up { n - 1 } else { 1 }) % n;
        self.dirty |= topic::EDIT;
    }
    pub fn work_again(&mut self, w: Which) {
        self.st.now = util::local_now();
        self.forget_line();
        self.st.log.again(w, self.st.now);
        self.st.day = self.st.today();
        self.hours_changed();
    }
    pub fn work_stop(&mut self, w: Which) {
        self.st.now = util::local_now();
        self.forget_line();
        self.st.log.stop(w, self.st.now);
        self.hours_changed();
    }
    pub fn work_delete(&mut self, w: Which) {
        // The others may have another place now.
        self.forget_line();
        self.st.log.delete(w);
        self.hours_changed();
    }
    /// Back into the field with it, to put it right.
    pub fn work_edit(&mut self, w: Which) {
        let Some(line) = self.st.log.get(w).map(|x| x.line(matches!(w, Which::Running(_)))) else { return };
        self.write_work(&line);
        self.st.fixing = Some(w);
        self.dirty |= topic::LISTS;
    }
    /// The table for the timesheet, of the day on show or of its week.
    pub fn work_copy(&mut self, week: bool) {
        let (from, days) = self.st.work_span(week);
        let rows = self.st.log.sheet(from, days, self.st.cfg.hours.step, util::local_now());
        if !rows.is_empty() && self.copy(&hours::table(&rows)) {
            self.say(tr("Copied"), &plural(rows.len() as u64, "row", "rows"));
        }
    }
    pub fn add_clients(&mut self, text: &str) {
        let new = hours::names(text);
        self.set(|c| c.hours.clients.extend(new));
    }

    /// Once a minute. While nobody is there the time is not theirs.
    pub fn work_goes_on(&mut self) {
        if self.st.log.running.is_empty() || util::idle_seconds() > ALONE {
            return;
        }
        if let Some(at) = self.st.log.seen(self.st.now) {
            self.forget_line();
            let at = self.st.clock(minutes(at));
            self.say(&tr("Hours: stopped at {}").replace("{}", &at), tr("Nobody was at the computer after that"));
            return self.hours_changed();
        }
        self.unsaved.hours = true;
        self.after(Tick::Save, 60_000);
        self.dirty |= topic::LISTS;
    }
}
