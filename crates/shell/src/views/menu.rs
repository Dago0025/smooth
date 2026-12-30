//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::jumps::{Entry, Jumps};
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;
use smooth_core::tasks::EXPLORER;
use std::rc::Rc;

struct Item {
    glyph: char,
    /// A picture instead of the sign.
    icon: String,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
const TITLE: f32 = 26.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Marks what stands over a group.
const HEAD: char = '\u{1}';
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn line(glyph: char, label: &str, act: Act) -> Option<Item> {
    Some(Item { glyph, icon: String::new(), label: label.into(), act, bad: false })
}
/// The menu of an app that has something to offer: that first, then what is needed often, and the rest behind one line.
fn own(st: &State, monitor: isize, id: &str, j: &Jumps) -> Vec<Option<Item>> {
    let entry = |e: &Entry| Some(Item { glyph: NONE, icon: e.icon.clone(), label: e.title.clone(), act: Act::Jump(id.into(), Rc::new(e.clone())), bad: false });
    let mut v = vec![];
    for g in &j.groups {
        if !g.name.is_empty() {
            v.push(line(HEAD, &g.name, Act::None));
        }
        v.extend(g.entries.iter().map(entry));
        v.push(None);
    }
    v.extend(j.tasks.iter().map(entry));
    let windows = st.windows_on(id, monitor).len();
    if !j.opens_window(tr("New window")) {
        v.push(match windows {
            0 => line(g::WINDOW, tr("Open"), Act::Launch(id.into())),
            _ => line(g::ADD, tr("New window"), Act::NewWindow(id.into())),
        });
    }
    if windows > 1 {
        v.push(line(g::APPS, tr("All windows"), Act::Windows(id.into())));
    }
    v.push(None);
    v.push(pin(st, id));
    v.push(line(g::MORE, tr("More…"), Act::Open(What::Menu(Menu::AppMore(id.into())))));
    v.extend(ends(id, windows));
    v
}
fn pin(st: &State, id: &str) -> Option<Item> {
    match st.tasks.iter().any(|t| t.id == *id && t.pinned) {
        true => line(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())),
        false => line(g::PIN, tr("Pin to the bar"), Act::Pin(id.into())),
    }
}
/// How the button of an app is on the bar, and what it stands for.
fn on_bar(st: &State, id: &str) -> Vec<Option<Item>> {
    let mut v = vec![match st.cfg.bar.icons.contains_key(id) {
        true => line(g::RESTART, tr("Original icon"), Act::ResetIcon(id.into())),
        false => line(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.into())),
    }];
    v.push(line(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.into())));
    if st.files() == Some(id) {
        v.push(line(g::FOLDER, tr("Back to Explorer for folders"), Act::Set(Rc::new(|c| c.bar.files = None))));
    } else if !id.starts_with("steam:") && !id.eq_ignore_ascii_case(EXPLORER) {
        let f = st.file_manager(id);
        v.push(line(g::FOLDER, tr("Use as file manager"), Act::Set(Rc::new(move |c| c.bar.files = Some(f.clone())))));
    }
    v
}
/// The ways to be done with an app that is open.
fn ends(id: &str, windows: usize) -> Vec<Option<Item>> {
    if windows == 0 {
        return vec![];
    }
    let mut v = vec![None, line(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.into()))];
    // Explorer is also the desktop.
    if !id.eq_ignore_ascii_case(EXPLORER) {
        v.push(line(g::STOP, tr("End task"), Act::EndTask(id.into())).map(|i| Item { bad: true, ..i }));
    }
    v
}
fn height(v: &[Option<Item>]) -> f32 {
    let row = |i: &Option<Item>| match i {
        Some(i) if i.glyph == HEAD => TITLE,
        Some(_) => ROW,
        None => GAP,
    };
    v.iter().map(row).sum::<f32>() + 14.0
}
/// How high a menu of the bar can be.
fn room(ctx: Ctx) -> f32 {
    ctx.h - crate::layout::STRIP - crate::layout::MARGIN - 4.0
}
fn items(st: &State, monitor: isize, room: f32, m: &Menu) -> Vec<Option<Item>> {
    let i = line;
    let bad = |glyph, label: &str, act| Some(Item { glyph, icon: String::new(), label: label.into(), act, bad: true });
    match m {
        Menu::App(id, j) if !j.is_empty() => {
            // On a low screen there are fewer places.
            let mut j = (**j).clone();
            loop {
                let v = own(st, monitor, id, &j);
                let places = j.groups.iter().map(|g| g.entries.len()).sum::<usize>();
                if places == 0 || height(&v) <= room {
                    return v;
                }
                j = j.within(places - 1);
            }
        }
        Menu::AppMore(id) => {
            let mut v = vec![];
            if !id.starts_with("steam:") {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(on_bar(st, id));
            v
        }
        Menu::App(id, _) => {
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(pin(st, id));
            v.extend(on_bar(st, id));
            v.extend(ends(id, windows));
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.push(i(g::FOLDER, tr("Put in a folder…"), Act::Open(What::Menu(Menu::ToFolder(id.clone())))));
            for (k, f) in st.cfg.bar.start_folders.iter().enumerate().filter(|(_, f)| f.apps.contains(id)) {
                v.push(i(g::CLOSE, &tr("Take out of {}").replace("{}", &f.name), Act::FolderTake(k, id.clone())));
            }
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::ToFolder(id) => {
            let mut v: Vec<_> = st.cfg.bar.start_folders.iter().enumerate().filter(|(_, f)| !f.apps.contains(id)).map(|(k, f)| i(g::FOLDER, &f.name, Act::FolderPut(k, id.clone()))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.push(i(g::ADD, tr("New folder"), Act::FolderNew(Some(id.clone()))));
            v
        }
        Menu::Folder(k) => {
            let mut v = vec![i(g::FOLDER, tr("Open"), Act::Folder(Some(*k))), i(g::EDIT, tr("Name and apps…"), Act::FolderArrange(*k, true)), None];
            if *k > 0 {
                v.push(i(g::LEFT, tr("Move back"), Act::FolderMove(*k, -1)));
            }
            if k + 1 < st.cfg.bar.start_folders.len() {
                v.push(i(g::RIGHT, tr("Move forward"), Act::FolderMove(*k, 1)));
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Remove the folder"), Act::FolderDelete(*k)));
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, icon: String::new(), label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
            i(g::TIMER, tr("Shut down later…"), Act::Open(What::Quick(Quick::Power))),
        ],
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, room(ctx), m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, height(&v))
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, room(ui.ctx), m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        if i.glyph == HEAD {
            ui.text(&i.label, a.cut_top(TITLE).inset(11.0, 0.0), 11.5, 600, c.dim);
            continue;
        }
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if !i.icon.is_empty() {
            // Until it is there its place stays empty.
            if let Some(b) = ui.st.icon(&i.icon) {
                ui.p.image_fit(&b, place, 1.0);
            }
        } else if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::jumps::Group;
    fn labels(v: &[Option<Item>]) -> Vec<&str> {
        v.iter().flatten().map(|i| i.label.as_str()).collect()
    }
    #[test]
    fn what_an_app_offers_comes_first_and_fits() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let st = State::new(Default::default(), look);
        let e = |t: &str, args: &str| Entry { title: t.into(), program: r"C:\a.exe".into(), args: args.into(), ..Default::default() };
        let j = Jumps { groups: vec![Group { name: "Favorites".into(), entries: (0..10).map(|i| e(&format!("f{i}"), &format!("{i}"))).collect() }], tasks: vec![e("Private", "--incognito")] };
        let m = Menu::App("a".into(), Rc::new(j));
        let v = items(&st, 0, 2000.0, &m);
        assert_eq!(labels(&v)[..2], ["Favorites", "f0"]);
        assert_eq!(labels(&v)[11..], ["Private", "Open", "Pin to the bar", "More…"]);
        let low = items(&st, 0, 400.0, &m);
        assert!(height(&low) <= 400.0 && labels(&low).contains(&"f0") && labels(&low).contains(&"Private"));
        // Without anything of its own the menu is the one it always was.
        let plain = items(&st, 0, 2000.0, &Menu::App("a".into(), Default::default()));
        assert!(labels(&plain).contains(&"Hide from the bar") && !labels(&plain).contains(&"More…"));
        assert!(labels(&items(&st, 0, 2000.0, &Menu::AppMore("a".into()))).contains(&"Hide from the bar"));
    }
}
