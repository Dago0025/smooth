//! What an app offers in the menu of its button: a new private window, favourite folders, what was open last.
//! Programs leave that with Windows (the "jump list"), in one file for each app. Here is where the file is, how it is taken apart, and
//! how much of it goes into a menu. The entries are shortcuts, which Windows reads itself.

/// The name of the file an app's list is in: a sum of the name Windows knows the app by.
pub fn file(id: &str) -> String {
    let mut sum = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        sum ^= b as u64;
        for _ in 0..8 {
            sum = (sum >> 1) ^ if sum & 1 == 1 { 0x92C6_4265_D321_39A4 } else { 0 };
        }
    }
    format!("{sum:x}{ENDING}")
}
pub const ENDING: &str = ".customDestinations-ms";

/// A part of such a file. The shortcuts are as they were saved.
#[derive(Clone, Debug, PartialEq)]
pub enum Part<'a> {
    /// With a heading of the app's own.
    Named(String, Vec<&'a [u8]>),
    /// What was used often or last, which Windows keeps itself.
    Frequent,
    Recent,
    /// What the app can do.
    Tasks(Vec<&'a [u8]>),
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    /// Go on after the mark at the end of a part.
    fn close(&mut self) -> Option<()> {
        let at = self.0.windows(4).position(|w| w == END)?;
        self.take(at + 4).map(drop)
    }
}
const END: [u8; 4] = [0xAB, 0xFB, 0xBF, 0xBA];
/// How the class of a shortcut is written, in front of each and in each.
const LINK: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];

/// Take a file apart. What is not understood is left out; the rest still counts.
pub fn read(file: &[u8]) -> Vec<Part<'_>> {
    let mut out = vec![];
    let mut r = Reader(file);
    let head = (r.u32(), r.u32(), r.u32());
    let (Some(2), Some(n), Some(_)) = head else { return out };
    for _ in 0..n.min(64) {
        let Some(p) = part(&mut r) else { break };
        out.extend(p);
        if r.close().is_none() {
            break;
        }
    }
    out
}
fn part<'a>(r: &mut Reader<'a>) -> Option<Option<Part<'a>>> {
    Some(match r.u32()? {
        0 => {
            let n = r.u16()?;
            let name: Vec<u16> = r.take(n * 2)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            Some(Part::Named(String::from_utf16_lossy(&name), links(r)?))
        }
        1 => match r.u32()? {
            1 => Some(Part::Frequent),
            2 => Some(Part::Recent),
            _ => None,
        },
        2 => Some(Part::Tasks(links(r)?)),
        _ => None,
    })
}
fn links<'a>(r: &mut Reader<'a>) -> Option<Vec<&'a [u8]>> {
    let mut out = vec![];
    for _ in 0..r.u32()? {
        // Files can be in there as well, in a form only Windows knows the length of. What comes after one is lost.
        let Some(n) = r.0.strip_prefix(&LINK).and_then(length) else { break };
        r.take(LINK.len());
        out.push(r.take(n)?);
    }
    Some(out)
}
/// How long a saved shortcut is (MS-SHLLINK).
fn length(b: &[u8]) -> Option<usize> {
    let mut r = Reader(b);
    if r.u32()? != 0x4C || r.take(16)? != LINK {
        return None;
    }
    let flags = r.u32()?;
    let has = |bit: u32| flags & (1 << bit) != 0;
    r.take(0x4C - 24)?;
    if has(0) {
        let n = r.u16()?;
        r.take(n)?;
    }
    if has(1) {
        let n = r.u32()? as usize;
        r.take(n.checked_sub(4)?)?;
    }
    // Name, relative path, folder, arguments, icon.
    for _ in (2..=6).filter(|b| has(*b)) {
        let n = r.u16()?;
        r.take(if has(7) { n * 2 } else { n })?;
    }
    loop {
        let n = r.u32()? as usize;
        if n < 4 {
            return Some(b.len() - r.0.len());
        }
        r.take(n - 4)?;
    }
}

/// Something an app offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub title: String,
    /// The program to start. Empty for an app from the Store, which is started by its name.
    pub program: String,
    pub args: String,
    pub dir: String,
    /// The key of its picture: a file, or one of the icons in a file, see `icon`.
    pub icon: String,
}
/// In front of the key of an icon that is one of several in a file.
pub const ICON: &str = "icon:";
pub fn icon(file: &str, index: i32) -> String {
    format!("{ICON}{file},{index}")
}
/// The file and the number of such a key.
pub fn icon_of(key: &str) -> Option<(&str, i32)> {
    let (file, index) = key.strip_prefix(ICON)?.rsplit_once(',')?;
    Some((file, index.parse().ok()?))
}
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub entries: Vec<Entry>,
}
/// What the menu of an app shows of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jumps {
    pub groups: Vec<Group>,
    pub tasks: Vec<Entry>,
}
/// As in the menus of Windows.
const PLACES: usize = 10;
const TASKS: usize = 6;
impl Jumps {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.tasks.is_empty()
    }
    /// Only what can be told apart, and no more than a menu holds. Each group gets its share; what one does not need goes to the next.
    pub fn tidy(mut self) -> Jumps {
        let good = |v: &mut Vec<Entry>| {
            let mut seen = std::collections::HashSet::new();
            v.retain(|e| !e.title.trim().is_empty() && seen.insert((e.program.to_lowercase(), e.args.clone())));
        };
        good(&mut self.tasks);
        self.tasks.truncate(TASKS);
        self.groups.iter_mut().for_each(|g| good(&mut g.entries));
        self.groups.retain(|g| !g.entries.is_empty());
        self.groups.truncate(3);
        self.share(PLACES);
        self
    }
    /// The same with at most `places` in the groups together, for a low screen. What the app can do always stays.
    pub fn within(&self, places: usize) -> Jumps {
        let mut j = self.clone();
        j.share(places);
        j
    }
    fn share(&mut self, places: usize) {
        let mut give = vec![0; self.groups.len()];
        let mut left = places;
        while left > 0 {
            let before = left;
            for (n, g) in give.iter_mut().zip(&self.groups) {
                if left > 0 && *n < g.entries.len() {
                    *n += 1;
                    left -= 1;
                }
            }
            if left == before {
                break;
            }
        }
        self.groups.iter_mut().zip(give).for_each(|(g, n)| g.entries.truncate(n));
        self.groups.retain(|g| !g.entries.is_empty());
    }
    /// Whether the app offers a new window itself, so that there need not be two. `label` is what ours is called.
    pub fn opens_window(&self, label: &str) -> bool {
        self.tasks.iter().any(|t| {
            let args: String = t.args.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            args.is_empty() || args.ends_with("newwindow") || t.title.to_lowercase() == label.to_lowercase()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A shortcut with nothing in it but arguments, as programs save them.
    fn link(args: &str) -> Vec<u8> {
        let mut b = 0x4Cu32.to_le_bytes().to_vec();
        b.extend(LINK);
        // A list of item ids, information about the file, arguments; all in UTF-16.
        b.extend((1u32 | 1 << 1 | 1 << 5 | 1 << 7).to_le_bytes());
        b.resize(0x4C, 0);
        b.extend([4, 0, 2, 0, 0, 0]);
        b.extend(8u32.to_le_bytes());
        b.extend([0xAB, 0xFB, 0xBF, 0xBA]);
        let a: Vec<u16> = args.encode_utf16().collect();
        b.extend((a.len() as u16).to_le_bytes());
        b.extend(a.iter().flat_map(|c| c.to_le_bytes()));
        // One block of properties, then the end.
        b.extend(12u32.to_le_bytes());
        b.extend([9; 8]);
        b.extend(0u32.to_le_bytes());
        b
    }
    fn list(v: &[Vec<u8>]) -> Vec<u8> {
        let mut b = (v.len() as u32).to_le_bytes().to_vec();
        for l in v {
            b.extend(LINK);
            b.extend(l);
        }
        b
    }
    fn whole(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut b: Vec<u8> = [2, parts.len() as u32, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
        for p in parts {
            b.extend(p);
            b.extend(END);
        }
        b
    }
    fn named(name: &str, v: &[Vec<u8>]) -> Vec<u8> {
        let n: Vec<u16> = name.encode_utf16().collect();
        let mut b = 0u32.to_le_bytes().to_vec();
        b.extend((n.len() as u16).to_le_bytes());
        b.extend(n.iter().flat_map(|c| c.to_le_bytes()));
        b.extend(list(v));
        b
    }
    fn entry(title: &str, args: &str) -> Entry {
        Entry { title: title.into(), program: r"C:\a.exe".into(), args: args.into(), ..Default::default() }
    }
    #[test]
    fn files_are_named_as_windows_does() {
        assert_eq!(file("Chrome"), "5d696d521de238c3.customDestinations-ms");
        assert_eq!(file("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a.customDestinations-ms");
        assert_eq!(file(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe"), "9b9cdc69c1c24e2b.customDestinations-ms");
    }
    #[test]
    fn an_icon_is_one_of_a_file() {
        assert_eq!(icon_of(&icon(r"C:\a, b\c.dll", -3)), Some((r"C:\a, b\c.dll", -3)));
        assert_eq!(icon_of(r"C:\a.exe"), None);
    }
    #[test]
    fn a_file_is_taken_apart() {
        let (a, b, c) = (link("--profile"), link(r#""C:\Lavoro è""#), link("--incognito"));
        let tasks = [2u32.to_le_bytes().to_vec(), list(std::slice::from_ref(&c))].concat();
        let recent = [1u32.to_le_bytes(), 2u32.to_le_bytes()].concat();
        let f = whole(&[named("Più visitati", &[a.clone(), b.clone()]), recent, tasks]);
        assert_eq!(read(&f), [Part::Named("Più visitati".into(), vec![&a, &b]), Part::Recent, Part::Tasks(vec![&c])]);
    }
    #[test]
    fn what_is_not_a_shortcut_does_not_spoil_the_rest() {
        let c = link("x");
        let mut odd = 0u32.to_le_bytes().to_vec();
        odd.extend([1, 0, b'A', 0, 1, 0, 0, 0]);
        odd.extend([7; 40]);
        let tasks = [2u32.to_le_bytes().to_vec(), list(std::slice::from_ref(&c))].concat();
        assert_eq!(read(&whole(&[odd, tasks])), [Part::Named("A".into(), vec![]), Part::Tasks(vec![&c])]);
    }
    #[test]
    fn broken_files_are_harmless() {
        let f = whole(&[named("A", &[link("x"), link("y")]), [2u32.to_le_bytes().to_vec(), list(&[link("z")])].concat()]);
        for n in 0..f.len() {
            read(&f[..n]);
            let mut g = f.clone();
            g[n] = 0xFF;
            read(&g);
        }
        assert!(read(b"").is_empty() && read(&[0xFF; 64]).is_empty());
    }
    #[test]
    fn a_menu_holds_a_fair_share_of_each() {
        let many = |t: &str, n: usize| Group { name: t.into(), entries: (0..n).map(|i| entry(&format!("{t}{i}"), &format!("{t}{i}"))).collect() };
        let j = Jumps { groups: vec![many("a", 12), many("b", 3), many("c", 0)], tasks: vec![entry("New", ""), entry("Again", ""), entry(" ", "-x")] }.tidy();
        assert_eq!(j.groups.iter().map(|g| g.entries.len()).collect::<Vec<_>>(), [7, 3]);
        assert_eq!(j.tasks.len(), 1, "the same thing twice, and one without a name");
        let low = j.within(3);
        assert_eq!(low.groups.iter().map(|g| g.entries.len()).collect::<Vec<_>>(), [2, 1]);
        assert!(j.within(0).groups.is_empty() && j.within(0).tasks == j.tasks);
    }
    #[test]
    fn one_new_window_is_enough() {
        let with = |title: &str, args: &str| Jumps { groups: vec![], tasks: vec![entry("Private", "--incognito"), entry(title, args)] };
        assert!(with("Neues Fenster", "").opens_window("New window"));
        assert!(with("Neues Fenster", "--new-window").opens_window("New window"));
        assert!(with("New Window", "-w new").opens_window("New window"));
        assert!(!with("Neuer Tab", "--new-tab").opens_window("New window"));
    }
}
