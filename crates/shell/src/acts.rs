//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::config::Folder;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::shutdown::Plan;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Whether an entry of a menu is done at once, without a window or a panel that would want the keyboard.
fn brings_nothing(a: &Act) -> bool {
    matches!(
        a,
        Act::None
            | Act::Pin(_)
            | Act::Unpin(_)
            | Act::StartPin(..)
            | Act::ResetIcon(_)
            | Act::HideApp(_)
            | Act::CloseApp(_)
            | Act::EndTask(_)
            | Act::EndProcess(_)
            | Act::Set(_)
            | Act::RestartExplorer
    )
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        let chosen = at.slot == Slot::Menu;
        if chosen {
            self.close_menu();
        }
        let done = chosen && brings_nothing(&a);
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    // The keyboard goes back to the same window, only later.
                    let before = self.before;
                    self.close(false);
                    self.before = before;
                }
                match m {
                    Menu::App(id, _) => self.app_menu(id, at),
                    m => self.open_menu(What::Menu(m), at.monitor, at.x, at.y),
                }
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = matches!(w, What::Widget(smooth_core::config::Island::Apps)).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Jump(id, e) => self.jump(id, (*e).clone()),
            Act::Pin(id) => {
                let mut v = self.st.own_pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.own_pins().to_vec();
                // The button of a file manager may stand for the pin of Explorer.
                v.retain(|p| smooth_core::tasks::button(p, self.st.files()) != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Folder(i) => {
                // What was typed belongs to the folder that is open now.
                self.set_field(Some(Field::Search));
                self.st.drafts.insert(Field::Search, TextBox::default());
                self.edited(Field::Search);
                self.st.drafts.remove(&Field::FolderApps);
                (self.st.folder, self.st.arrange) = (i, false);
                self.dirty |= topic::VIEW;
            }
            Act::FolderNew(app) => {
                let i = self.st.cfg.bar.start_folders.len();
                let pinned = crate::views::start::pinned(&self.st);
                self.set(|c| {
                    c.bar.start_folders.push(Folder { name: tr("New folder").into(), apps: vec![] });
                    if let Some(a) = app {
                        c.bar.put_in_folder(i, &a, pinned);
                    }
                });
                self.act(Act::FolderArrange(i, true), at);
            }
            Act::FolderPut(i, app) => {
                let pinned = crate::views::start::pinned(&self.st);
                self.set(|c| c.bar.put_in_folder(i, &app, pinned));
            }
            Act::FolderTake(i, app) => self.set(|c| {
                if let Some(f) = c.bar.start_folders.get_mut(i) {
                    f.apps.retain(|a| *a != app);
                }
            }),
            Act::FolderMove(i, by) => self.set(|c| {
                let to = i.saturating_add_signed(by);
                if i.max(to) < c.bar.start_folders.len() {
                    c.bar.start_folders.swap(i, to);
                }
            }),
            Act::FolderDelete(i) => {
                self.act(Act::Folder(None), at);
                self.set(|c| {
                    if i < c.bar.start_folders.len() {
                        c.bar.start_folders.remove(i);
                    }
                });
            }
            Act::FolderArrange(i, on) => {
                self.act(Act::Folder(Some(i)), at);
                if on {
                    let mut t = TextBox::new(self.st.cfg.bar.start_folders.get(i).map_or("", |f| f.name.as_str()));
                    t.select_all();
                    self.st.drafts.insert(Field::FolderName, t);
                    // A new one wants a name first, another one more apps.
                    let new = self.st.cfg.bar.start_folders.get(i).is_some_and(|f| f.name == tr("New folder"));
                    self.set_field(Some(if new { Field::FolderName } else { Field::FolderApps }));
                    self.st.arrange = true;
                }
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                // Windows of Explorer may be under the button of another file manager. It is also the desktop, so it stays.
                let desktop = |exe: &str| self.st.files() == Some(&id) && exe.to_lowercase().ends_with("\\explorer.exe");
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).filter(|w| !desktop(&w.exe)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::OffIn(secs) => {
                let now = util::local_now();
                self.plan_off(Some(Plan::new(now + secs, now)));
            }
            Act::OffLater(secs) => {
                let now = util::local_now();
                self.plan_off(self.st.off.map(|p| p.later(secs, now)));
            }
            Act::OffNever => self.plan_off(None),

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Chats => {
                self.show_tab(Tab::Chats, at);
            }
            Act::Hours => self.show_hours(at),
            Act::Todo => {
                self.show_tab(Tab::Todo, at);
            }
            Act::WorkFor(name) => self.work_for(&name),
            Act::WorkStop(w) => self.work_stop(w),
            Act::WorkAgain(w) => self.work_again(w),
            Act::WorkEdit(w) => self.work_edit(w),
            Act::WorkDelete(w) => self.work_delete(w),
            Act::WorkCopy(week) => self.work_copy(week),
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sign(c) => self.write_sign(c),
            Act::SignCopy(c) => self.copy_sign(c),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::TaskDone(id) => {
                let Some(t) = self.st.tasks_of_google.list.iter_mut().find(|t| t.id == id) else { return };
                t.done ^= true;
                crate::tasks::tick(&self.link, t, t.done);
                self.dirty |= topic::LISTS | topic::AGENDA;
            }
            Act::TasksScript => {
                if self.copy(smooth_core::google_tasks::SCRIPT) {
                    self.say(tr("Copied"), "Google Apps Script");
                }
            }
            Act::TasksForget => {
                crate::tasks::forget();
                self.st.tasks_of_google = Default::default();
                self.dirty |= topic::VIEW | topic::LISTS | topic::AGENDA;
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear(tab) => {
                let ids: Vec<u32> = self.st.notes_on(tab).map(|n| n.id).collect();
                self.st.notes.retain(|n| !ids.contains(&n.id));
                self.to.notes(notify::Cmd::RemoveAll(ids));
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy_code(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::WholeDay(on) => {
                self.st.whole_day = on;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                let files = self.st.cfg.bar.files.clone();
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    crate::files::open(&u, files.as_ref());
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                let files = self.st.cfg.bar.files.clone();
                util::thread("open", move || crate::files::reveal(&p, files.as_ref()));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                self.st.autostart = on;
                jobs::autostart(&self.link, Some(on));
                self.dirty |= topic::VIEW;
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::GoogleSignIn => {
                self.st.google.waiting = true;
                self.dirty |= topic::VIEW;
                crate::google::sign_in(&self.link);
            }
            Act::GoogleStop => {
                self.st.google.waiting = false;
                self.dirty |= topic::VIEW;
                crate::google::stop_waiting();
            }
            Act::GoogleSignOut(email) => crate::google::sign_out(&self.link, email),
            Act::GoogleForget => crate::google::forget_client(&self.link),
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
        if done {
            self.leave_menu();
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    /// The menu of an app waits a moment for what the app offers, as nothing may move in it once it is there.
    fn app_menu(&mut self, id: String, at: At) {
        jobs::jumps(&self.link, id.clone(), self.st.whose(&id));
        self.asked = Some((id, at.monitor, at.x, at.y));
        self.later(Tick::Jumps, 250);
    }
    /// It has come, or it takes too long. What comes late is there the next time.
    pub fn open_app_menu(&mut self) {
        self.cancel(Tick::Jumps);
        let Some((id, monitor, x, y)) = self.asked.take() else { return };
        let j = self.jumps.get(&id).cloned().unwrap_or_default();
        self.open_menu(What::Menu(Menu::App(id, j)), monitor, x, y);
    }
    fn jump(&mut self, id: String, e: smooth_core::jumps::Entry) {
        self.expect();
        self.close(false);
        self.starts(&id);
        let files = self.st.cfg.bar.files.clone();
        util::thread("launch", move || {
            if e.args.is_empty() && std::path::Path::new(&e.program).is_dir() {
                crate::files::open(&e.program, files.as_ref());
            } else {
                smooth_platform::jumps::start(&id, &e);
            }
        });
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn copy_code(&self, t: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), t)
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Work => self.take_line(),
            Field::Client => {
                clear(self);
                // Another one can follow right away.
                self.add_clients(&text);
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day, key: String::new() });
                        self.todos_changed();
                        self.after(Tick::Tasks, 0);
                    }
                    (_, m) if self.st.target().is_some() => {
                        let to = self.st.target().cloned().unwrap_or_default();
                        crate::google::add(&self.link, &to, e.title, day, m);
                        self.st.day = day;
                        self.dirty |= topic::VIEW;
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::Off => {
                let now = util::local_now();
                if let Some(at) = quickadd::moment(&text, now) {
                    clear(self);
                    self.set_field(None);
                    self.plan_off(Some(Plan::new(at, now)));
                } else if !text.is_empty() {
                    let hint = tr("At {}, or in 45 min…").replace("{}", &self.st.clock(23 * 60 + 30));
                    self.say(tr("That is not a time"), &hint);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                // Several can be pasted at once.
                let urls: Vec<String> = text.split_whitespace().map(|u| u.replacen("webcal://", "https://", 1)).collect();
                if urls.iter().any(|u| !u.starts_with("https://")) {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if !urls.is_empty() {
                    clear(self);
                    // Another one can follow right away.
                    self.set(|c| c.feeds.calendars.extend(urls));
                }
            }
            Field::TasksScript => {
                if text.is_empty() {
                } else if crate::tasks::introduce(&text) {
                    clear(self);
                    self.set_field(None);
                    self.st.tasks_of_google.linked = true;
                    self.after(Tick::Tasks, 0);
                    self.dirty |= topic::VIEW;
                } else {
                    self.say(tr("That is not the address"), tr("It begins with https://script.google.com/ and ends with /exec"));
                }
            }
            Field::GoogleClient => {
                if text.is_empty() {
                } else if crate::google::introduce(&text) {
                    clear(self);
                    self.set_field(None);
                    self.st.google.ready = true;
                    self.dirty |= topic::VIEW;
                } else {
                    self.say(tr("That is not the file"), tr("Google gives it for a client of the kind “Desktop app”"));
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            // On to its apps.
            Field::FolderName => self.set_field(Some(Field::FolderApps)),
            Field::FolderApps => {
                let first = self.st.folder.filter(|_| !text.is_empty()).and_then(|i| Some((i, crate::views::start::others(&self.st, self.st.cfg.bar.start_folders.get(i)?).first()?.id.clone())));
                match first {
                    Some((i, id)) => {
                        clear(self);
                        self.act(Act::FolderPut(i, id), self.keyboard());
                    }
                    // Nothing more to add.
                    None if text.is_empty() => self.act(Act::FolderArrange(self.st.folder.unwrap_or(0), false), self.keyboard()),
                    None => {}
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::FolderName => {
                if let Some(i) = self.st.folder.filter(|_| !t.is_empty()) {
                    self.set(|c| {
                        if let Some(f) = c.bar.start_folders.get_mut(i) {
                            f.name = t;
                        }
                    });
                }
            }
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
