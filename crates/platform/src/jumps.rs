//! What apps offer in the menu of their button, read from where they have left it with Windows. `core::jumps` knows the form.
use crate::util::{reg_u32, take, text};
use smooth_core::jumps::{self, Entry, Group, Jumps, Part};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;

/// Whose list is wanted.
#[derive(Clone, Debug, Default)]
pub struct Who {
    /// The names Windows may know the app by, the likeliest first.
    pub ids: Vec<String>,
    /// Its program, if that is known.
    pub program: String,
    /// Shows folders, so without places of its own it gets those pinned in Explorer.
    pub files: bool,
}
/// What lists of Windows are called here.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub recent: String,
    pub frequent: String,
    pub pinned: String,
}

/// Look it up and tell.
pub fn ask(who: Who, names: Names, post: impl FnOnce(Jumps) + Send + 'static) {
    // Shortcuts want a thread that shares its objects with nobody.
    let own = std::thread::Builder::new().name("jumps".into()).spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        post(read(&who, &names));
        CoUninitialize();
    });
    if let Err(e) = own {
        eprintln!("cannot start a thread: {e}");
    }
}

fn dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Recent\CustomDestinations"))
}
fn read(who: &Who, names: &Names) -> Jumps {
    let mut ids = who.ids.clone();
    ids.extend(who.ids.iter().chain([&who.program]).filter_map(|p| known(p)));
    let file = dir().and_then(|d| ids.iter().find_map(|id| std::fs::read(d.join(jumps::file(id))).ok()).or_else(|| by_program(&d, who)));
    let mut out = Jumps::default();
    match &file {
        Some(f) => {
            for p in jumps::read(f) {
                let mut group = |name: &str, entries| out.groups.push(Group { name: name.into(), entries });
                match p {
                    Part::Named(name, v) => group(&plain(&name), entries(&v)),
                    Part::Recent => group(&names.recent, documents(&ids, ADLT_RECENT, who)),
                    Part::Frequent => group(&names.frequent, documents(&ids, ADLT_FREQUENT, who)),
                    Part::Tasks(v) => out.tasks = entries(&v),
                }
            }
        }
        // Without a list of its own an app has the files that were open last.
        None if !who.files => out.groups.push(Group { name: names.recent.clone(), entries: documents(&ids, ADLT_RECENT, who) }),
        None => {}
    }
    // What is used often is no choice of anybody's; the pinned folders are.
    let chosen = |f: &Vec<u8>| jumps::read(f).iter().any(|p| matches!(p, Part::Named(_, v) if !v.is_empty()));
    if who.files && !file.as_ref().is_some_and(chosen) {
        let pinned = pinned_folders();
        if !pinned.is_empty() {
            out.groups = vec![Group { name: names.pinned.clone(), entries: pinned }];
        }
    }
    out.tidy()
}
/// Programs may give themselves a name only once they run. Then the list is the one that starts this program.
fn by_program(dir: &Path, who: &Who) -> Option<Vec<u8>> {
    if who.program.is_empty() || !who.ids.iter().any(|i| i.contains('\\')) {
        return None;
    }
    let mut all: Vec<_> =
        std::fs::read_dir(dir).ok()?.flatten().filter(|f| f.file_name().to_string_lossy().ends_with(jumps::ENDING)).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.into_iter().take(100).find_map(|(_, p)| {
        let b = std::fs::read(p).ok()?;
        let one = jumps::read(&b).into_iter().rev().find_map(|p| match p {
            Part::Named(_, v) | Part::Tasks(v) => v.iter().find_map(|l| entry(l).ok()),
            _ => None,
        })?;
        one.program.eq_ignore_ascii_case(&who.program).then_some(b)
    })
}
/// The name of a program that gave itself none: its path, with the folders of Windows by their numbers.
fn known(path: &str) -> Option<String> {
    [FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_System, FOLDERID_SystemX86, FOLDERID_Windows].iter().find_map(|f| {
        let dir = unsafe { SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None) }.map(take).ok()?;
        let rest = path.get(dir.len()..).filter(|r| r.starts_with('\\') && path[..dir.len()].eq_ignore_ascii_case(&dir))?;
        Some(format!("{{{f:?}}}{rest}"))
    })
}

fn entries(v: &[&[u8]]) -> Vec<Entry> {
    v.iter().filter_map(|l| entry(l).ok()).collect()
}
fn entry(saved: &[u8]) -> Result<Entry> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistStream>()?.Load(&SHCreateMemStream(Some(saved)).ok_or(E_OUTOFMEMORY)?)?;
        from_link(&l)
    }
}
/// Known to Windows by this name, but not to the bindings: what an app from the Store wants to be told.
const CONTEXT: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 20 };
unsafe fn from_link(l: &IShellLinkW) -> Result<Entry> {
    let store: IPropertyStore = l.cast()?;
    let get = |k: &PROPERTYKEY| store.GetValue(k).and_then(|v| PropVariantToStringAlloc(&v)).map(take).unwrap_or_default();
    let mut long = vec![0u16; 32_768];
    let _ = l.GetPath(&mut long, std::ptr::null_mut(), 0);
    let program = expand(&text(&long));
    long.fill(0);
    let mut args = l.GetArguments(&mut long).map(|_| text(&long)).unwrap_or_default();
    if program.is_empty() && args.is_empty() {
        args = get(&CONTEXT);
    }
    long.fill(0);
    let dir = l.GetWorkingDirectory(&mut long).map(|_| expand(&text(&long))).unwrap_or_default();
    long.fill(0);
    let mut index = 0;
    let icon = l.GetIconLocation(&mut long, &mut index).map(|_| expand(&text(&long))).unwrap_or_default();
    let mut title = plain(&get(&PKEY_Title));
    if title.is_empty() && args.is_empty() {
        title = crate::util::file_stem(&program);
    }
    let icon = match (icon.is_empty(), program.is_empty()) {
        (false, _) => jumps::icon(&icon, index),
        (true, false) => program.clone(),
        _ => String::new(),
    };
    Ok(Entry { title, program, args, dir, icon })
}
fn expand(s: &str) -> String {
    if !s.contains('%') {
        return s.into();
    }
    let mut out = vec![0u16; 32_768];
    unsafe { ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut out)) };
    text(&out)
}
/// A name can be the number of a text in some file. Names in packages cannot be looked up from here.
fn plain(s: &str) -> String {
    let mut out = [0u16; 512];
    match s.starts_with('@') {
        true => unsafe { SHLoadIndirectString(&HSTRING::from(s), &mut out, None) }.map(|_| text(&out)).unwrap_or_default(),
        false if s.starts_with("ms-resource:") => String::new(),
        false => s.into(),
    }
}

/// Files Windows has written down for an app.
fn documents(ids: &[String], kind: APPDOCLISTTYPE, who: &Who) -> Vec<Entry> {
    // Switched off in the settings of Windows, the old ones may still be there.
    if reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackDocs") == Some(0) {
        return vec![];
    }
    let list = |id: &String| -> Result<Vec<Entry>> {
        unsafe {
            let l: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
            l.SetAppID(&HSTRING::from(id))?;
            let all: IObjectArray = l.GetList(kind, 10)?;
            Ok((0..all.GetCount()?)
                .filter_map(|i| match all.GetAt::<IShellItem>(i) {
                    Ok(f) => file(&f, &who.program),
                    Err(_) => from_link(&all.GetAt::<IShellLinkW>(i).ok()?).ok(),
                })
                .collect())
        }
    };
    ids.iter().filter_map(|id| list(id).ok()).find(|v| !v.is_empty()).unwrap_or_default()
}
/// A file, to be opened with this program if it is known, or else with its usual one.
fn file(i: &IShellItem, with: &str) -> Option<Entry> {
    let (path, title) = unsafe { (take(i.GetDisplayName(SIGDN_FILESYSPATH).ok()?), take(i.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)) };
    let (program, args) = if with.is_empty() { (path.clone(), String::new()) } else { (with.into(), format!("\"{path}\"")) };
    Some(Entry { title, program, args, dir: String::new(), icon: path })
}
/// The folders pinned under "Quick access" in Explorer.
fn pinned_folders() -> Vec<Entry> {
    let read = || -> Result<Vec<Entry>> {
        unsafe {
            let mut pinned = PROPERTYKEY::default();
            PSGetPropertyKeyFromName(w!("System.Home.IsPinned"), &mut pinned)?;
            let all: IShellItem = SHCreateItemFromParsingName(w!("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}"), None)?;
            let list: IEnumShellItems = all.BindToHandler(None, &BHID_EnumItems)?;
            let mut out = vec![];
            loop {
                let (mut one, mut n) = ([None], 0);
                if list.Next(&mut one, Some(&mut n)).is_err() || n == 0 || out.len() == 20 {
                    return Ok(out);
                }
                let Some(i) = one[0].take() else { return Ok(out) };
                if i.cast::<IShellItem2>()?.GetBool(&pinned).is_ok_and(|b| b.as_bool()) {
                    out.extend(file(&i, ""));
                }
            }
        }
    };
    read().unwrap_or_default()
}

/// Do what was chosen. `id` is the name of the app, for those from the Store.
pub fn start(id: &str, e: &Entry) -> bool {
    if e.program.is_empty() {
        let go = || -> Result<u32> {
            unsafe {
                let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)?;
                m.ActivateApplication(&HSTRING::from(id), &HSTRING::from(e.args.as_str()), AO_NONE)
            }
        };
        return go().is_ok();
    }
    if Path::new(&e.dir).is_dir() {
        crate::util::run_in(&e.program, &e.args, &e.dir, false)
    } else {
        crate::util::run(&e.program, &e.args, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantChangeType, PROPVARIANT, PVCHF_DEFAULT};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::Common::IObjectCollection;

    fn link(program: &str, args: &str, title: &str, icon: (&str, i32)) -> Result<IShellLinkW> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(program))?;
            l.SetArguments(&HSTRING::from(args))?;
            l.SetIconLocation(&HSTRING::from(icon.0), icon.1)?;
            let s: IPropertyStore = l.cast()?;
            let mut name = PROPVARIANT::default();
            PropVariantChangeType(&mut name, &PROPVARIANT::from(title), PVCHF_DEFAULT, VT_LPWSTR)?;
            s.SetValue(&PKEY_Title, &name)?;
            s.Commit()?;
            Ok(l)
        }
    }
    fn array(v: &[IShellLinkW]) -> Result<IObjectArray> {
        unsafe {
            let c: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            for l in v {
                c.AddObject(l)?;
            }
            c.cast()
        }
    }
    /// Leaves a list with Windows the way a program does, and finds it again.
    #[test]
    fn a_list_comes_back_as_it_was_left() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let windows = std::env::var("SystemRoot").unwrap();
        let (id, program) = (format!("Smooth.Test.{}", std::process::id()), format!(r"{windows}\explorer.exe"));
        let folder = r"%SystemRoot%\System32\imageres.dll";
        let list: Result<ICustomDestinationList> = unsafe { CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER) };
        let list = list.unwrap();
        let leave = || -> Result<()> {
            unsafe {
                list.SetAppID(&HSTRING::from(&id))?;
                let mut n = 0;
                let _: IObjectArray = list.BeginList(&mut n)?;
                let favourites = [link(&program, r#""C:\Windows\Fonts""#, "Caratteri", (folder, 3))?, link(&program, r#""C:\Windows""#, "Windows", (folder, 3))?];
                list.AppendCategory(w!("Preferiti"), &array(&favourites)?)?;
                list.AddUserTasks(&array(&[link(&program, "--new-window", "Nuova finestra", (&program, 0))?])?)?;
                list.CommitList()
            }
        };
        leave().unwrap();
        let find = |ids: &[&str]| read(&Who { ids: ids.iter().map(|i| i.to_string()).collect(), program: program.clone(), files: false }, &Default::default());
        let (found, by_program) = (find(&["Nobody", &id]), find(&[r"C:\nobody.exe"]));
        let _ = unsafe { list.DeleteList(&HSTRING::from(&id)) };
        let g = &found.groups[0];
        assert_eq!((g.name.as_str(), g.entries.len()), ("Preferiti", 2));
        assert_eq!((g.entries[0].title.as_str(), g.entries[0].args.as_str()), ("Caratteri", r#""C:\Windows\Fonts""#));
        assert!(g.entries[0].program.eq_ignore_ascii_case(&program), "{found:?}");
        assert_eq!(jumps::icon_of(&g.entries[0].icon).map(|i| (i.0.to_lowercase(), i.1)), Some((folder.replace("%SystemRoot%", &windows).to_lowercase(), 3)));
        assert_eq!(found.tasks[0].title, "Nuova finestra");
        assert!(found.opens_window(""));
        assert_eq!(by_program, found, "found by what it starts");
        assert!(find(&["Smooth.Test.None"]).is_empty());
    }
    #[test]
    fn programs_without_a_name_go_by_their_folder() {
        let windows = std::env::var("SystemRoot").unwrap();
        assert_eq!(known(&format!(r"{windows}\System32\notepad.exe")).unwrap(), r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe");
        assert_eq!(known(r"D:\Tools\a.exe"), None);
    }
}
