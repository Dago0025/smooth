//! The tab for the timesheet: what is being worked on, and what was.
use crate::state::*;
use crate::ui::*;
use smooth_core::date::minutes;
use smooth_core::hours::{offer, Which, Work};
use smooth_core::i18n::{capital, long_date, tr};
use smooth_core::{rect, Rect};

const ROW: f32 = 36.0;
/// Below this height the names have no place.
const LOW: f32 = 190.0;

/// `1:24`, hours and minutes.
pub fn short(secs: i64) -> String {
    let m = secs.max(0) / 60;
    format!("{}:{:02}", m / 60, m % 60)
}
/// `1:24:05`: that it goes on can be seen.
fn exact(secs: i64) -> String {
    format!("{}:{:02}", short(secs), secs.max(0) % 60)
}
/// `Client · what`.
pub fn title(w: &Work) -> String {
    let client = if w.client.is_empty() { tr("To be assigned") } else { &w.client };
    [client, &w.note].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let names = a.h >= LOW;
    let mut head = a.cut_top(28.0);
    a.cut_top(4.0);
    let sum = |week| {
        let (from, days) = st.work_span(week);
        st.log.total(from, days, st.now)
    };
    let (day, week) = (sum(false), sum(true));
    if week > 0 {
        for (label, tip, on, act) in [(tr("Week"), tr("Copy the week"), true, Act::WorkCopy(true)), (tr("Day"), tr("Copy the day"), day > 0, Act::WorkCopy(false))] {
            if on {
                let w = ui.p.measure(label, 13.0, 600) + 40.0;
                let s = ui.button(head.cut_right(w), Some(g::COPY), label, Kind::Quiet, act);
                (s.label, s.tip) = (tip.into(), Some(tip.into()));
                head.cut_right(2.0);
            }
        }
    }
    head.cut_left(4.0);
    let name = if st.day == st.today() { tr("Today").to_string() } else { capital(&long_date(st.day)) };
    for (text, weight, col) in [(name, 400, c.dim), (short(day), 600, c.text), (format!("· {} {}", tr("Week").to_lowercase(), short(week)), 400, c.faint)] {
        let w = ui.p.measure(&text, 13.0, weight).ceil() + 2.0;
        ui.text(&text, head.cut_left(w.min(head.w)), 13.0, weight, col);
        head.cut_left(6.0);
    }

    let hint = if st.day == st.today() { tr("Client: what you are doing") } else { tr("Client: what you did, 45m") };
    let glyph = if st.fixing.is_some() { g::EDIT } else { g::ADD };
    ui.field(a.cut_bottom(36.0), Field::Work, hint, Some(glyph), 13.0);
    a.cut_bottom(6.0);
    let known = st.clients();
    let offered = if names && st.fixing.is_none() { offer(st.draft(Field::Work), &known, 8) } else { vec![] };
    // What runs already need not be started.
    let runs = st.log.running.as_ref().filter(|w| w.note.is_empty()).map(|w| &w.client);
    let offered: Vec<_> = offered.into_iter().filter(|k| Some(*k) != runs).collect();
    if !offered.is_empty() {
        let mut row = a.cut_bottom(28.0);
        a.cut_bottom(6.0);
        for name in offered {
            let w = (ui.p.measure(name, 13.0, 600) + 26.0).min(180.0);
            if w > row.w {
                break;
            }
            ui.button(row.cut_left(w), None, name, Kind::Normal, Act::WorkFor(name.clone())).label = tr("Start work for {}").replace("{}", name);
            row.cut_left(6.0);
        }
    }
    let rows = st.log.list(st.day, 1, st.now).len();
    if rows == 0 {
        ui.empty(a, g::CLOCK, tr("Nothing written down"), tr("“Rossi: call 45m” or “Rossi: site 9-10:30”; without a time it starts now"));
    } else {
        ui.out.body = Some((a, rows as f32 * ROW));
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (which, w) in st.log.list(st.day, 1, st.now) {
        let runs = which == Which::Running;
        let mut r = a.cut_top(ROW);
        let hit = rect(r.x, r.y + 1.0, r.w, ROW - 2.0);
        if runs || st.fixing == Some(which) {
            ui.p.fill(hit, 10.0, c.accent.alpha(if runs { 0.16 } else { 0.08 }));
        }
        let s = ui.spot(hit, &title(&w), 10.0, Act::WorkEdit(which));
        s.detail = short(w.secs());
        s.tip = Some(tr("Change").into());
        r.cut_left(8.0);
        ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::WorkDelete(which));
        if runs {
            // In words: a sign alone looks as if the time stood still.
            let wide = ui.p.measure(tr("Stop"), 13.0, 600).ceil() + 26.0;
            ui.button(r.cut_right(wide).center(wide, 26.0), None, tr("Stop"), Kind::Primary, Act::WorkStop);
            r.cut_right(10.0);
            ui.right(&exact(w.secs()), r.cut_right(62.0), 13.0, 600, c.accent);
        } else {
            ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::PLAY, tr("Go on with it"), Act::WorkAgain(which)).tip = Some(tr("Go on with it").into());
            r.cut_right(4.0);
            ui.right(&short(w.secs()), r.cut_right(46.0), 13.0, 600, c.text);
        }
        r.cut_right(10.0);
        let at = |t| st.clock(minutes(t));
        let when = if runs { tr("from {}").replace("{}", &at(w.start)) } else { format!("{}–{}", at(w.start), at(w.end)) };
        ui.text(&when, r.cut_left(if st.h24() { 88.0 } else { 132.0 }), 12.0, 400, c.dim);
        r.cut_left(6.0);
        let (name, col) = if w.client.is_empty() { (tr("To be assigned"), c.warn) } else { (w.client.as_str(), c.text) };
        let wide = (ui.p.measure(name, 13.0, 600).ceil() + 2.0).min(r.w * 0.6);
        ui.text(name, r.cut_left(wide), 13.0, 600, col);
        r.cut_left(8.0);
        ui.text(&w.note, r, 13.0, 400, c.dim);
    }
}
