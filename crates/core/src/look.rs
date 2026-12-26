//! Looking into a file without opening it: what kind it is, how it is shown, and what other programs may ask for.

/// How something is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Picture,
    /// Drawn from its shapes, at any size.
    Vector,
    Pdf,
    Video,
    Sound,
    /// What is packed inside.
    Archive,
    /// A presentation.
    Slides,
    /// Columns written as text.
    Table,
    Markdown,
    Text,
    /// Whatever Windows or an installed program can show of it.
    Other,
}

const PICTURES: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "gif", "bmp", "dib", "webp", "tif", "tiff", "ico", "cur", "heic", "heif", "avif", "jxl", "jxr", "wdp", "dds", "cr2", "cr3", "nef", "arw", "dng", "raf", "orf",
    "rw2",
];
const VIDEOS: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "m2ts", "mts", "3gp", "3g2", "asf"];
const SOUNDS: &[&str] = &["mp3", "m4a", "aac", "flac", "wav", "wma", "ogg", "oga", "opus", "aif", "aiff"];
/// Those Windows opens like a folder.
const ARCHIVES: &[&str] = &["zip", "7z", "rar", "tar", "tgz", "gz", "bz2", "xz", "zst", "cab", "jar", "apk"];
/// Text, whatever its first bytes look like and whatever program feels responsible.
const TEXTS: &[&str] = &[
    "txt",
    "log",
    "json",
    "jsonc",
    "json5",
    "yml",
    "yaml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "env",
    "xml",
    "xsl",
    "xsd",
    "html",
    "htm",
    "css",
    "scss",
    "sass",
    "less",
    "js",
    "mjs",
    "cjs",
    "jsx",
    "tsx",
    "vue",
    "svelte",
    "astro",
    "php",
    "phtml",
    "twig",
    "blade",
    "py",
    "rb",
    "rs",
    "go",
    "java",
    "kt",
    "kts",
    "gradle",
    "swift",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "cs",
    "lua",
    "pl",
    "r",
    "sql",
    "sh",
    "bash",
    "zsh",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "reg",
    "inf",
    "gs",
    "po",
    "pot",
    "srt",
    "vtt",
    "diff",
    "patch",
    "tex",
    "rst",
    "graphql",
    "proto",
    "lock",
    "gitignore",
    "gitattributes",
    "editorconfig",
    "htaccess",
    "dockerfile",
    "makefile",
];

pub fn extension(path: &str) -> String {
    let name = file_name(path);
    match name.rsplit_once('.') {
        Some((_, e)) => e.to_lowercase(),
        // `Dockerfile`, `Makefile`.
        None => name.to_lowercase(),
    }
}
/// The last part of a path; a drive is its own name.
pub fn file_name(path: &str) -> &str {
    let p = path.trim_end_matches(['\\', '/']);
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

/// The kind by the name, and by the first bytes where the name does not tell.
pub fn kind(path: &str, folder: bool, head: &[u8]) -> Kind {
    if folder {
        return Kind::Folder;
    }
    let e = extension(path);
    let has = |l: &[&str]| l.contains(&e.as_str());
    // Two very different things have the same ending: recordings and TypeScript.
    if e == "ts" {
        return if head.first() == Some(&0x47) && !is_text(head) { Kind::Video } else { Kind::Text };
    }
    match () {
        _ if e == "svg" => Kind::Vector,
        _ if e == "pdf" || head.starts_with(b"%PDF-") => Kind::Pdf,
        _ if has(PICTURES) => Kind::Picture,
        _ if has(VIDEOS) => Kind::Video,
        _ if has(SOUNDS) => Kind::Sound,
        _ if has(ARCHIVES) => Kind::Archive,
        _ if has(&["pptx", "pptm", "ppsx", "ppsm", "potx"]) => Kind::Slides,
        _ if has(&["csv", "tsv", "tab"]) => Kind::Table,
        _ if has(&["md", "markdown", "mdown", "mkd"]) => Kind::Markdown,
        _ if has(TEXTS) => Kind::Text,
        _ => Kind::Other,
    }
}

/// Whether the beginning of a file reads like text.
pub fn is_text(head: &[u8]) -> bool {
    if head.is_empty() || head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]) {
        return true;
    }
    if head.contains(&0) {
        return false;
    }
    let odd = head.iter().filter(|b| **b < 32 && !matches!(b, b'\t' | b'\n' | b'\r' | 12 | 27)).count();
    match std::str::from_utf8(head) {
        Ok(_) => odd * 50 <= head.len(),
        // Cut off in the middle of a letter.
        Err(e) if e.error_len().is_none() => odd * 50 <= head.len(),
        // Old Western text has some letters of its own, but not many.
        Err(_) => odd == 0 && head.iter().filter(|b| **b >= 0x80).count() * 5 <= head.len(),
    }
}

/// The text of a file: UTF-8, UTF-16 with its mark, or else Windows-1252. Line ends become `\r\n`, as the text boxes of
/// Windows want them.
pub fn decode(b: &[u8]) -> String {
    let wide = |big: bool| {
        let u: Vec<u16> = b[2..].as_chunks::<2>().0.iter().map(|c| if big { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) }).collect();
        String::from_utf16_lossy(&u)
    };
    let s = if b.starts_with(&[0xff, 0xfe]) {
        wide(false)
    } else if b.starts_with(&[0xfe, 0xff]) {
        wide(true)
    } else {
        let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
        match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
            Err(_) => b.iter().map(|c| western(*c)).collect(),
        }
    };
    let mut out = String::with_capacity(s.len() + s.len() / 30);
    let mut before = '\0';
    for c in s.chars() {
        match c {
            '\n' if before == '\r' => {}
            '\n' | '\r' => out.push_str("\r\n"),
            // A text box would end here.
            '\0' => out.push('\u{fffd}'),
            c => out.push(c),
        }
        before = c;
    }
    out
}
fn western(b: u8) -> char {
    const HIGH: [char; 32] =
        ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    match b {
        0x80..=0x9f => HIGH[b as usize - 0x80],
        b => b as char,
    }
}

/// What can be asked of the preview, by Smooth itself or by another program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Show this; if it is what is shown, close.
    Toggle(String),
    /// Show this instead of what is shown. Nothing happens if nothing is.
    Switch(String),
    /// Take the keyboard.
    Focus,
    Close,
}
impl Ask {
    /// One line: `Toggle|C:\a file.txt`, `Switch|…` or `Close`.
    pub fn read(line: &str) -> Option<Ask> {
        let line = line.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n', '\0']);
        let (what, path) = line.split_once('|').unwrap_or((line, ""));
        let full = || is_full(path).then(|| path.to_string());
        match what.trim() {
            "Toggle" => full().map(Ask::Toggle),
            "Switch" => full().map(Ask::Switch),
            "Focus" => Some(Ask::Focus),
            "Close" => Some(Ask::Close),
            _ => None,
        }
    }
    pub fn line(&self) -> String {
        match self {
            Ask::Toggle(p) => format!("Toggle|{p}"),
            Ask::Switch(p) => format!("Switch|{p}"),
            Ask::Focus => "Focus".into(),
            Ask::Close => "Close".into(),
        }
    }
}
/// `C:\…` or `\\server\…`: a path that means the same to every program.
fn is_full(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with(r"\\") || b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}
/// Paths of Windows do not care about capitals or a stroke at the end.
pub fn same(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    n(a) == n(b)
}

/// What another file manager needs to be told so that its space bar opens this preview: the program, and what to send
/// when the selection moves. The form is the one Arke reads.
pub fn for_arke(exe: &str) -> (String, String) {
    (format!(r#"pipe:\\.\pipe\{} Toggle|{{file}} || "{exe}" --look {{file}}"#, pipe("{sid}")), "Switch|{file}".into())
}
/// The name of the pipe for one user.
pub fn pipe(sid: &str) -> String {
    format!("Smooth.Look.{sid}")
}

/// The size of a window for content of `w`×`h`, with `bar` more on top, on a screen with that much room. Shrinks, never
/// enlarges, and does not get smaller than is useful.
pub fn fit(w: f32, h: f32, bar: f32, room: (f32, f32)) -> (f32, f32) {
    let max = ((room.0 * 0.82).floor(), (room.1 * 0.86).floor() - bar);
    let k = (max.0 / w.max(1.0)).min(max.1 / h.max(1.0)).min(1.0);
    let (lw, lh) = (420f32.min(max.0), 240f32.min(max.1));
    ((w * k).round().clamp(lw, max.0), (h * k).round().clamp(lh, max.1) + bar)
}

/// The size a drawing asks for: its own, or else that of its `viewBox`.
pub fn svg_size(s: &str) -> Option<(f32, f32)> {
    let tag = &s[s.find("<svg")? + 4..];
    let tag = &tag[..tag.find('>')?];
    let value = |name: &str| {
        let mut rest = tag;
        loop {
            let i = rest.find(name)?;
            let before = rest[..i].chars().next_back();
            let after = rest[i + name.len()..].trim_start();
            // Not the end of another name, such as `stroke-width`.
            if before.is_some_and(char::is_whitespace) && after.starts_with('=') {
                let v = after[1..].trim_start();
                let q = v.chars().next().filter(|q| matches!(q, '"' | '\''))?;
                return v[1..].split(q).next();
            }
            rest = &rest[i + name.len()..];
        }
    };
    let length = |v: &str| -> Option<f32> {
        let v = v.trim();
        let n = v.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let k = match &v[n.len()..] {
            "" | "px" => 1.0,
            "pt" => 96.0 / 72.0,
            "mm" => 96.0 / 25.4,
            "cm" => 96.0 / 2.54,
            "in" => 96.0,
            _ => return None,
        };
        n.parse::<f32>().ok().map(|n| n * k).filter(|n| n.is_finite() && *n > 0.0)
    };
    let own = value("width").and_then(length).zip(value("height").and_then(length));
    own.or_else(|| {
        let b: Vec<f32> = value("viewBox")?.split([' ', ',', '\n', '\t']).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
        (b.len() == 4 && b[2] > 0.0 && b[3] > 0.0).then(|| (b[2], b[3]))
    })
}

/// The same for what has no shape of its own, such as text: each side by itself.
pub fn room(w: f32, h: f32, bar: f32, room: (f32, f32)) -> (f32, f32) {
    let max = ((room.0 * 0.82).floor(), (room.1 * 0.86).floor() - bar);
    fit(w.min(max.0), h.min(max.1), bar, room)
}

/// Where a picture is and how large, after turning the wheel at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// 1: as large as fits.
    pub by: f32,
    /// How far its middle is from the middle of the view.
    pub x: f32,
    pub y: f32,
}
impl Default for Zoom {
    fn default() -> Self {
        Zoom { by: 1.0, x: 0.0, y: 0.0 }
    }
}
impl Zoom {
    /// Larger or smaller, with the point `at` (from the middle of the view) staying where it is.
    pub fn at(self, factor: f32, at: (f32, f32)) -> Zoom {
        let by = (self.by * factor).clamp(1.0, 32.0);
        if by < 1.01 {
            return Zoom::default();
        }
        let k = by / self.by;
        Zoom { by, x: at.0 - (at.0 - self.x) * k, y: at.1 - (at.1 - self.y) * k }
    }
    /// Moved, but not further than the edge: `shown` is the size at 1, `view` the room.
    pub fn moved(self, dx: f32, dy: f32, shown: (f32, f32), view: (f32, f32)) -> Zoom {
        let free = |s: f32, v: f32| ((s * self.by - v) / 2.0).max(0.0);
        let (fx, fy) = (free(shown.0, view.0), free(shown.1, view.1));
        Zoom { by: self.by, x: (self.x + dx).clamp(-fx, fx), y: (self.y + dy).clamp(-fy, fy) }
    }
}

/// `1:05`, `1:02:03`.
pub fn clock(seconds: i64) -> String {
    let s = seconds.max(0);
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        let k = |p: &str, h: &[u8]| kind(p, false, h);
        assert_eq!(kind(r"C:\a.png", true, b""), Kind::Folder);
        assert_eq!([k(r"C:\A.JPG", b""), k(r"C:\a.svg", b"<svg"), k(r"C:\a.pdf", b""), k(r"C:\a", b"%PDF-1.7")], [Kind::Picture, Kind::Vector, Kind::Pdf, Kind::Pdf]);
        assert_eq!([k(r"C:\a.PPTX", b"PK"), k(r"C:\a.csv", b""), k(r"C:\README.md", b"")], [Kind::Slides, Kind::Table, Kind::Markdown]);
        assert_eq!([k(r"C:\a.mkv", b""), k(r"C:\a.flac", b""), k(r"C:\a.tar.gz", b"")], [Kind::Video, Kind::Sound, Kind::Archive]);
        assert_eq!(
            [k(r"C:\x.y\Dockerfile", b""), k(r"C:\.htaccess", b""), k(r"C:\a.docx", b"PK"), k(r"C:\a.ts", b"import x"), k(r"C:\a.ts", &[0x47, 0x40, 0, 0x10])],
            [Kind::Text, Kind::Text, Kind::Other, Kind::Text, Kind::Video]
        );
    }
    #[test]
    fn text_or_not() {
        assert!(is_text(b""));
        assert!(is_text("perché è così\n".as_bytes()));
        assert!(is_text(&"perché".as_bytes()[..6]), "cut in the middle of a letter");
        assert!(is_text(b"perch\xe9 no, un testo di una volta"));
        assert!(!is_text(b"MZ\x90\0\x03\0"));
        assert!(!is_text(&[0x89, 0xd0, 0xf3, 0xe1, 0xb1, 0x9a, 0xe1, 0x31]));
    }
    #[test]
    fn letters_and_lines() {
        assert_eq!(decode("\u{feff}a\nb\r\nc\rd".as_bytes()), "a\r\nb\r\nc\r\nd");
        assert_eq!(decode(b"a\n\nb"), "a\r\n\r\nb");
        assert_eq!(decode(&[0xff, 0xfe, b'a', 0, 0xe8, 0]), "aè");
        assert_eq!(decode(&[0xfe, 0xff, 0, b'a']), "a");
        assert_eq!(decode(b"\x80 5 perch\xe9"), "€ 5 perché");
        assert_eq!(decode(&"così".as_bytes()[..4]), "cos", "half a letter at the end is left out");
        assert_eq!(decode(b"a\0b"), "a\u{fffd}b");
    }
    #[test]
    fn what_others_ask() {
        let a = Ask::read("Toggle|C:\\q\\資料 夾\\a|b.txt\r\n");
        assert_eq!(a, Some(Ask::Toggle("C:\\q\\資料 夾\\a|b.txt".into())));
        assert_eq!(Ask::read("Switch|\\\\server\\share\\a.txt"), Some(Ask::Switch("\\\\server\\share\\a.txt".into())));
        assert_eq!(Ask::read("Close\r\n"), Some(Ask::Close));
        for bad in ["", "Toggle", "Toggle|", "Toggle|a.txt", "Open|C:\\a", "Toggle|http://a", "Toggle|C:"] {
            assert_eq!(Ask::read(bad), None, "{bad}");
        }
        for a in [Ask::Toggle("C:\\a".into()), Ask::Switch("D:\\".into()), Ask::Focus, Ask::Close] {
            assert_eq!(Ask::read(&a.line()), Some(a));
        }
        assert!(same("c:\\A\\", "C:/a") && !same("C:\\a", "C:\\b"));
    }
    #[test]
    fn what_arke_is_told() {
        let (program, switch) = for_arke(r"C:\Program Files\smooth.exe");
        assert_eq!(program, r#"pipe:\\.\pipe\Smooth.Look.{sid} Toggle|{file} || "C:\Program Files\smooth.exe" --look {file}"#);
        // Filled in, both are lines this understands.
        let (_, message) = program.split_once(' ').unwrap();
        let message = message.split_once(" || ").unwrap().0.replace("{file}", r"C:\a b.txt");
        assert_eq!(Ask::read(&message), Some(Ask::Toggle(r"C:\a b.txt".into())));
        assert_eq!(Ask::read(&switch.replace("{file}", r"C:\c")), Some(Ask::Switch(r"C:\c".into())));
    }
    #[test]
    fn sizes() {
        let room = (1920.0, 1040.0);
        assert_eq!(fit(800.0, 600.0, 44.0, room), (800.0, 644.0));
        let (w, h) = fit(6000.0, 4000.0, 44.0, room);
        assert!(w <= 1575.0 && h <= 895.0 && ((w / (h - 44.0)) - 1.5).abs() < 0.01);
        assert_eq!(fit(16.0, 16.0, 44.0, room), (420.0, 284.0));
        assert_eq!(super::room(860.0, 5000.0, 44.0, room), (860.0, 894.0), "text stays as wide as it is");
        let small = fit(5000.0, 10.0, 44.0, (300.0, 200.0));
        assert!(small.0 <= 300.0 && small.1 <= 200.0);
    }
    #[test]
    fn drawings() {
        assert_eq!(svg_size(r#"<?xml?><svg stroke-width="3" width="24px" height='12' viewBox="0 0 9 9">"#), Some((24.0, 12.0)));
        assert_eq!(svg_size(r#"<svg width="100%" height="100%" viewBox="0 0, 30 20"><rect width="5"/>"#), Some((30.0, 20.0)));
        assert_eq!([svg_size("<svg>"), svg_size("<svg width="), svg_size(""), svg_size(r#"<svg viewBox="0 0 0 0">"#)], [None; 4]);
    }
    #[test]
    fn the_point_under_the_pointer_stays() {
        let z = Zoom::default().at(2.0, (100.0, -50.0));
        assert_eq!((z.by, z.x, z.y), (2.0, -100.0, 50.0));
        assert_eq!(z.at(0.4, (3.0, 3.0)), Zoom::default());
        let m = z.moved(-1e4, 1e4, (400.0, 100.0), (400.0, 300.0));
        assert_eq!((m.x, m.y), (-200.0, 0.0));
    }
    #[test]
    fn times() {
        assert_eq!([clock(-1), clock(65), clock(3723)], ["0:00", "1:05", "1:02:03"]);
    }
}
