//! What an installer of Windows (MSI) would put on the computer, as something to read. Nothing in it is run.
use crate::i18n::{plural, tr};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    /// With its folder.
    pub path: String,
    pub size: u64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub maker: String,
    /// `x64;1033`, as it is written in the summary.
    pub template: String,
    /// `ALLUSERS`: for the whole computer, or only for whoever installs it.
    pub everybody: Option<bool>,
    pub about: String,
    pub link: String,
    pub features: Vec<String>,
    pub services: Vec<String>,
    pub shortcuts: Vec<String>,
    /// The first ones by path.
    pub files: Vec<File>,
    pub count: usize,
    pub size: u64,
}

/// Names are written `SHORT~1.TXT|The long name.txt`.
pub fn long(name: &str) -> &str {
    name.split_once('|').map_or(name, |n| n.1)
}
/// Where the folders are, from rows of (folder, the one it is in, name).
pub struct Folders(HashMap<String, (String, String)>);
impl Folders {
    pub fn new(rows: impl IntoIterator<Item = (String, String, String)>) -> Folders {
        Folders(rows.into_iter().map(|(id, up, name)| (id, (up, name))).collect())
    }
    pub fn path(&self, id: &str) -> String {
        let (mut parts, mut at) = (vec![], id);
        // A broken package may lead in circles.
        for _ in 0..64 {
            if let Some(n) = known(at) {
                parts.push(n);
                break;
            }
            let Some((up, name)) = self.0.get(at) else { break };
            if up.is_empty() || up == at {
                break;
            }
            // `where it goes:where it is in the package`; a dot is the folder above.
            let name = long(name.split(':').next().unwrap_or(name));
            if name != "." && !name.is_empty() {
                parts.push(name);
            }
            at = up;
        }
        parts.reverse();
        parts.join("\\")
    }
}
/// The folders Windows fills in by itself.
fn known(id: &str) -> Option<&'static str> {
    // Those of merged parts have an id after a dot.
    Some(match id.split('.').next().unwrap_or(id) {
        "ProgramFilesFolder" | "ProgramFiles64Folder" | "ProgramFiles6432Folder" => "Program Files",
        "CommonFilesFolder" | "CommonFiles64Folder" | "CommonFiles6432Folder" => r"Program Files\Common Files",
        "WindowsFolder" => "Windows",
        "SystemFolder" | "System64Folder" | "System6432Folder" => r"Windows\System32",
        "FontsFolder" => r"Windows\Fonts",
        "AppDataFolder" => "%APPDATA%",
        "LocalAppDataFolder" => "%LOCALAPPDATA%",
        "CommonAppDataFolder" => "ProgramData",
        "DesktopFolder" => "Desktop",
        "ProgramMenuFolder" => "Start",
        "StartupFolder" => "Startup",
        "PersonalFolder" => "Documents",
        _ => return None,
    })
}

impl Package {
    /// As Markdown. `bytes` writes a size.
    pub fn markdown(&self, bytes: impl Fn(u64) -> String) -> String {
        let mut o = String::new();
        let name = if self.name.is_empty() { tr("Installer") } else { &self.name };
        let _ = writeln!(o, "# {}\n", plain(name));
        if !self.about.is_empty() {
            let _ = writeln!(o, "{}\n", plain(&self.about));
        }
        let kind = self.template.split(';').next().unwrap_or_default();
        let kind = match kind.trim() {
            "Intel" => "x86",
            "x64" | "AMD64" => "x64",
            k => k,
        };
        let who = match self.everybody {
            Some(true) => tr("all users of this computer"),
            Some(false) => tr("only you"),
            None => "",
        };
        let size = if self.count > 0 { format!("{}, {}", plural(self.count as u64, "file", "files"), bytes(self.size)) } else { String::new() };
        let facts = [(tr("Version"), self.version.as_str()), (tr("Publisher"), &self.maker), (tr("For"), kind), (tr("Installs for"), who), (tr("Installs"), &size), (tr("Website"), &self.link)];
        let lines: Vec<String> = facts.iter().filter(|f| !f.1.is_empty()).map(|(k, v)| format!("**{}:** {}", plain(k), plain(v))).collect();
        let _ = writeln!(o, "{}\n", lines.join("\\\n"));
        for (title, all) in [(tr("Parts"), &self.features), (tr("Services of Windows"), &self.services), (tr("Shortcuts it creates"), &self.shortcuts)] {
            if !all.is_empty() {
                let _ = writeln!(o, "## {}\n", plain(title));
                for s in all.iter().take(40) {
                    let _ = writeln!(o, "- {}", plain(s));
                }
                if all.len() > 40 {
                    o.push_str("- …\n");
                }
                o.push('\n');
            }
        }
        if !self.files.is_empty() {
            let _ = writeln!(o, "## {}\n\n| {} | {} |\n|---|---:|", plain(tr("Files")), plain(tr("Name")), plain(tr("Size")));
            for f in &self.files {
                let _ = writeln!(o, "| {} | {} |", plain(&f.path), plain(&bytes(f.size)));
            }
            if self.count > self.files.len() {
                o.push_str("| … | |\n");
            }
        }
        o
    }
}
/// So that nothing in it is taken for Markdown.
fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.trim().chars() {
        match c {
            c if c.is_control() => o.push(' '),
            c if c.is_ascii_punctuation() => o.extend(['\\', c]),
            c => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folders() -> Folders {
        let r = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        Folders::new([
            r("TARGETDIR", "", "SourceDir"),
            r("ProgramFiles64Folder", "TARGETDIR", "."),
            r("INSTALLDIR", "ProgramFiles64Folder", "MYAPP~1|My App:Source"),
            r("Lang", "INSTALLDIR", "lang"),
            r("Same", "Lang", "."),
            r("Ring", "Gnir", "a"),
            r("Gnir", "Ring", "b"),
        ])
    }
    #[test]
    fn where_things_go() {
        let f = folders();
        assert_eq!(f.path("Same"), r"Program Files\My App\lang");
        assert_eq!(f.path("ProgramMenuFolder.ABC"), "Start");
        assert_eq!([f.path("TARGETDIR"), f.path("nowhere")], ["", ""]);
        assert!(f.path("Ring").len() < 200);
    }
    #[test]
    fn to_read() {
        let p = Package {
            name: "My_App | <b>".into(),
            version: "1.2.3".into(),
            template: "Intel;1040".into(),
            files: vec![File { path: r"Program Files\a|b.txt".into(), size: 5 }],
            count: 2,
            size: 9,
            ..Default::default()
        };
        let m = p.markdown(|n| format!("{n} B"));
        assert!(m.starts_with("# My\\_App \\| \\<b\\>\n"), "{m}");
        assert!(m.contains("**Version:** 1\\.2\\.3\\\n**For:** x86\\\n**Installs:** 2 files"), "{m}");
        assert!(m.contains("| Program Files\\\\a\\|b\\.txt | 5 B |\n| … | |"), "{m}");
        // Nothing is said about what is not known.
        assert!(!m.contains("Publisher") && !m.contains("## Parts"));
    }
}
