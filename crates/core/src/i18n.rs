//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// The languages there are texts for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tongue {
    #[default]
    English,
    Polish,
    Italian,
}
impl Tongue {
    /// By the name of a locale: `it-IT`, `pl`.
    pub fn of(locale: &str) -> Tongue {
        match locale.get(..2).map(str::to_ascii_lowercase).as_deref() {
            Some("pl") => Tongue::Polish,
            Some("it") => Tongue::Italian,
            _ => Tongue::English,
        }
    }
    /// `en`, `pl`, `it`.
    pub fn code(self) -> &'static str {
        ["en", "pl", "it"][self as usize]
    }
}

static TONGUE: AtomicU8 = AtomicU8::new(0);

pub fn speak(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    [Tongue::English, Tongue::Polish, Tongue::Italian][TONGUE.load(Ordering::Relaxed) as usize % 3]
}
/// `1,5` instead of `1.5`.
pub fn decimal(s: String) -> String {
    if tongue() == Tongue::English {
        s
    } else {
        s.replace('.', ",")
    }
}

type Table = HashMap<&'static str, &'static str>;
fn table(t: Tongue) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static IT: OnceLock<Table> = OnceLock::new();
    let read = |s: &'static str| s.lines().filter_map(|l| l.split_once(" = ")).collect();
    match t {
        Tongue::English => None,
        Tongue::Polish => Some(PL.get_or_init(|| read(include_str!("pl.txt")))),
        Tongue::Italian => Some(IT.get_or_init(|| read(include_str!("it.txt")))),
    }
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// Whether every other language has this text.
pub fn known(en: &str) -> bool {
    [Tongue::Polish, Tongue::Italian].iter().all(|t| table(*t).is_some_and(|t| t.contains_key(en)))
}

/// `n` of something: `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"])`. Polish has three forms;
/// languages with two have the words in their list of texts.
pub fn plural(n: u64, one: &'static str, many: &'static str, pl: [&str; 3]) -> String {
    let word = if tongue() == Tongue::Polish {
        match (n, n % 10, n % 100) {
            (1, ..) => pl[0],
            (_, 2..=4, t) if !(12..=14).contains(&t) => pl[1],
            _ => pl[2],
        }
    } else if n == 1 {
        tr(one)
    } else {
        tr(many)
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];

const MONTHS_IT: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const DAYS_IT: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];

pub fn weekday(w: usize) -> &'static str {
    match tongue() {
        Tongue::English => DAYS[w % 7],
        Tongue::Polish => DAYS_PL[w % 7],
        Tongue::Italian => DAYS_IT[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        Tongue::English => &DAYS[w % 7][..3],
        Tongue::Polish => SHORT_PL[w % 7],
        Tongue::Italian => &DAYS_IT[w % 7][..3],
    }
}
/// The name of a month on its own, at the beginning of a line.
pub fn month(m: u8) -> String {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        Tongue::English => MONTHS[i].into(),
        Tongue::Polish => MONTHS_PL_NOM[i].into(),
        Tongue::Italian => capital(MONTHS_IT[i]),
    }
}
/// Polish and Italian names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `giovedì 24 dicembre`.
pub fn long_date(d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday(d.weekday());
    match tongue() {
        Tongue::English => format!("{day}, {} {}", MONTHS[i], d.d),
        Tongue::Polish => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Tongue::Italian => format!("{day} {} {}", d.d, MONTHS_IT[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let p = ["plik", "pliki", "plików"];
        let f = |n| plural(n, "file", "files", p);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        speak(Tongue::Polish);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        speak(Tongue::Italian);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "giovedì 24 dicembre");
        assert_eq!((month(12), weekday_short(4), plural(1, "day", "days", p), plural(3, "day", "days", p)), ("Dicembre".into(), "ven", "1 giorno".into(), "3 giorni".into()));
        speak(Tongue::English);
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
    /// No text may be in one language only, and what is filled in later has its place in all of them.
    #[test]
    fn the_lists_agree() {
        let (pl, it) = (table(Tongue::Polish).unwrap(), table(Tongue::Italian).unwrap());
        for (en, t) in pl {
            assert_eq!(it.get(en).map(|i| i.matches("{}").count()), Some(t.matches("{}").count()), "{en}");
        }
        assert_eq!((Tongue::of("it-IT"), Tongue::of("PL"), Tongue::of("de-DE"), Tongue::of("")), (Tongue::Italian, Tongue::Polish, Tongue::English, Tongue::English));
    }
}
