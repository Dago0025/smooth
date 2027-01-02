//! The tab for the agents: what Claude and Antigravity are working on. What they have said in notifications follows below it.
use crate::state::*;
use crate::ui::*;
use smooth_core::agents::Phase;
use smooth_core::i18n::{pair, tr};
use smooth_core::works::{Who, Work};
use smooth_core::{rect, Rect};

/// As high as a notification, as both are in one list.
pub const ROW: f32 = 62.0;

/// How it stands, in one word or two.
fn stands(p: Phase) -> &'static str {
    match p {
        Phase::Idle => tr("Stopped"),
        p => super::bar::doing(p),
    }
}
/// All that is known about how it goes.
fn state(st: &State, w: &Work) -> String {
    let mut out = vec![stands(w.phase).to_string()];
    out.extend(w.step.map(|(a, b)| format!("{a}/{b}")));
    if w.tools > 0 {
        out.push(smooth_core::i18n::plural(w.tools as u64, "tool used", "tools used"));
    }
    if let Some((name, since)) = &w.tool {
        // For long at the same: it may well be waiting for a permission, which it does not tell.
        let long = super::bar::utc(st) - since >= 60;
        out.push(if long { format!("{name} {}", tr("for {}").replace("{}", &super::home::ago(st, *since))) } else { name.clone() });
    }
    if !w.next.is_empty() {
        out.push(pair(tr("Comes next"), &w.next));
    }
    out.join(" · ")
}
/// The project, or what it is about if there is none.
fn heads(w: &Work) -> (&str, &str) {
    match (w.project.as_str(), w.title.as_str()) {
        ("", "") => (w.who.name(), ""),
        ("", t) => (t, ""),
        (p, t) => (p, t),
    }
}
/// For the bubble on the bar: who works on what.
pub fn says(st: &State) -> String {
    st.works.iter().filter(|w| w.phase == Phase::Working || w.phase.waits()).map(|w| pair(w.who.name(), heads(w).0)).collect::<Vec<_>>().join(", ")
}

pub fn body(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    for w in &st.works {
        let mut r = a.cut_top(ROW);
        let hit = rect(r.x, r.y + 1.0, r.w, ROW - 2.0);
        let ((head, title), state) = (heads(w), state(st, w));
        let app = st.app_behind(w.who);
        let s = ui.spot(hit, &pair(w.who.name(), format!("{head}. {title}")), 12.0, app.map_or(Act::None, |a| Act::App(a.id.clone())));
        s.detail = state.clone();
        s.tip = (!w.next.is_empty()).then(|| pair(tr("Comes next"), &w.next));
        r.cut_left(8.0);
        let icon = r.cut_left(34.0).center(32.0, 32.0);
        match app {
            Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
            None if w.who == Who::Claude => super::marks::draw(ui.p, w.who.name(), icon.center(22.0, 22.0), c.text),
            None => ui.p.icon(g::ROBOT, icon, 18.0, c.dim),
        }
        r.cut_left(10.0);
        r.cut_right(8.0);
        let when = super::home::ago(st, w.at);
        let wide = (ui.p.measure(&when, 11.5, 400) + 4.0).max(56.0);
        ui.right(&when, rect(r.right() - wide, r.y + 8.0, wide, 16.0), 11.5, 400, c.faint);
        ui.text(head, rect(r.x, r.y + 5.0, r.w - wide - 8.0, 20.0), 13.0, 600, c.text);
        ui.text(title, rect(r.x, r.y + 23.0, r.w, 17.0), 12.0, 400, c.dim);
        let col = match w.phase {
            Phase::Working => c.accent,
            Phase::Question | Phase::Approval | Phase::Failed => c.warn,
            Phase::Done | Phase::Idle => c.faint,
        };
        let mut low = rect(r.x, r.y + 39.0, r.w, 16.0);
        if let (Some((n, of)), Phase::Working) = (w.step, w.phase) {
            let line = low.cut_right(64.0).center(64.0, 4.0);
            ui.p.fill(line, 2.0, c.track);
            let part = ui.fixed(rect(line.x, line.y, (line.w * n as f32 / of as f32).max(4.0), line.h), line);
            ui.p.fill(part, 2.0, c.accent);
            low.cut_right(10.0);
        }
        ui.text(&state, low, 11.5, 400, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state as demo, Easel};
    use smooth_platform::notify::Note;

    fn work(phase: Phase) -> Work {
        Work { id: "a".into(), who: Who::Antigravity, title: "Menu".into(), project: "Site".into(), phase, step: Some((3, 7)), tools: 0, tool: None, next: String::new(), at: 0 }
    }
    #[test]
    fn what_agents_say_is_with_what_they_do() {
        let mut st = demo();
        let note = |id, app: &str| Note {
            id,
            app: app.into(),
            aumid: String::new(),
            title: "Hi".into(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
            chat: None,
        };
        st.notes = vec![note(1, "Claude"), note(2, "Mail")];
        let on = |st: &State, t| st.notes_on(t).map(|n| n.id).collect::<Vec<_>>();
        assert_eq!((on(&st, Tab::Agents), on(&st, Tab::Notes)), (vec![], vec![1, 2]), "without a tab they are with the others");
        st.cfg.works.tab = true;
        assert_eq!((on(&st, Tab::Agents), on(&st, Tab::Notes)), (vec![1], vec![2]));
        (st.works, st.tab) = (vec![work(Phase::Working)], Tab::Agents);
        let easel = Easel::new();
        let out = easel.draw(&st, screen(1080.0), (420.0, 2.0 * ROW), super::super::home::body);
        assert_eq!(out.spots.iter().filter(|s| matches!(s.act, Act::NoteOpen(_))).map(|s| s.r.y > ROW).collect::<Vec<_>>(), [true], "below the work");
        assert!(out.spots[0].label.contains("Site. Menu"), "{}", out.spots[0].label);
    }
    #[test]
    fn only_who_works_is_named_on_the_bar() {
        let mut st = demo();
        st.works = vec![work(Phase::Working), Work { id: "b".into(), project: "Shop".into(), ..work(Phase::Done) }];
        assert_eq!(says(&st), "Antigravity: Site");
    }
}
