//! Reading the database that an installer of Windows (MSI) is. It is only read: nothing is installed and nothing in it runs.
use crate::util::text;
use smooth_core::msi::{long, File, Folders, Package};
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows::Win32::System::ApplicationInstallationAndServicing::*;

/// Closes what it stands for.
struct Handle(MSIHANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            MsiCloseHandle(self.0);
        }
    }
}

fn field(record: &Handle, i: u32) -> String {
    let mut b = vec![0u16; 256];
    unsafe {
        let mut n = b.len() as u32;
        let mut r = MsiRecordGetStringW(record.0, i, Some(PWSTR(b.as_mut_ptr())), Some(&mut n));
        if r == ERROR_MORE_DATA.0 {
            n += 1;
            b = vec![0; n as usize];
            r = MsiRecordGetStringW(record.0, i, Some(PWSTR(b.as_mut_ptr())), Some(&mut n));
        }
        if r == ERROR_SUCCESS.0 {
            text(&b)
        } else {
            String::new()
        }
    }
}
/// The rows a question brings, with `N` columns. None if the package has no such table.
fn rows<const N: usize>(db: &Handle, sql: &str) -> Vec<[String; N]> {
    let mut out = vec![];
    unsafe {
        let mut v = MSIHANDLE::default();
        if MsiDatabaseOpenViewW(db.0, &HSTRING::from(sql), &mut v) != ERROR_SUCCESS.0 {
            return out;
        }
        let v = Handle(v);
        if MsiViewExecute(v.0, MSIHANDLE::default()) != ERROR_SUCCESS.0 {
            return out;
        }
        loop {
            let mut r = MSIHANDLE::default();
            if MsiViewFetch(v.0, &mut r) != ERROR_SUCCESS.0 {
                return out;
            }
            let r = Handle(r);
            out.push(std::array::from_fn(|i| field(&r, i as u32 + 1)));
        }
    }
}
/// For which computers and languages it is, from the summary.
fn template(db: &Handle) -> String {
    const TEMPLATE: u32 = 7;
    unsafe {
        let mut s = MSIHANDLE::default();
        if MsiGetSummaryInformationW(db.0, None, 0, &mut s) != ERROR_SUCCESS.0 {
            return String::new();
        }
        let s = Handle(s);
        let (mut b, mut n, mut kind, mut int) = ([0u16; 256], 256u32, 0u32, 0i32);
        let r = MsiSummaryInfoGetPropertyW(s.0, TEMPLATE, &mut kind, &mut int, None, Some(PWSTR(b.as_mut_ptr())), Some(&mut n));
        if r == ERROR_SUCCESS.0 {
            text(&b)
        } else {
            String::new()
        }
    }
}

/// What is in an installer, with at most `max` of its files.
pub fn read(path: &str, max: usize) -> Option<Package> {
    let mut db = MSIHANDLE::default();
    // No name for the way to open it: only to read.
    if unsafe { MsiOpenDatabaseW(&HSTRING::from(path), PCWSTR::null(), &mut db) } != ERROR_SUCCESS.0 {
        return None;
    }
    let db = Handle(db);
    let about: HashMap<String, String> = rows::<2>(&db, "SELECT `Property`, `Value` FROM `Property`").into_iter().map(|[k, v]| (k, v)).collect();
    if about.is_empty() {
        return None;
    }
    let get = |k: &str| about.get(k).cloned().unwrap_or_default();
    let folders = Folders::new(rows::<3>(&db, "SELECT `Directory`, `Directory_Parent`, `DefaultDir` FROM `Directory`").into_iter().map(|[a, b, c]| (a, b, c)));
    let parts: HashMap<String, String> = rows::<2>(&db, "SELECT `Component`, `Directory_` FROM `Component`").into_iter().map(|[c, d]| (c, folders.path(&d))).collect();
    let mut files: Vec<File> = rows::<3>(&db, "SELECT `FileName`, `Component_`, `FileSize` FROM `File`")
        .into_iter()
        .map(|[name, part, size]| {
            let dir = parts.get(&part).map_or("", |d| d.as_str());
            let name = long(&name);
            File { path: if dir.is_empty() { name.into() } else { format!("{dir}\\{name}") }, size: size.parse().unwrap_or(0) }
        })
        .collect();
    files.sort_by_cached_key(|f| f.path.to_lowercase());
    let (count, size) = (files.len(), files.iter().map(|f| f.size).sum());
    files.truncate(max);
    let names = |sql: &str| -> Vec<String> {
        let mut v: Vec<String> = rows::<1>(&db, sql).into_iter().map(|[n]| long(&n).to_string()).filter(|n| !n.is_empty()).collect();
        v.sort_by_key(|n| n.to_lowercase());
        v.dedup();
        v
    };
    Some(Package {
        name: get("ProductName"),
        version: get("ProductVersion"),
        maker: get("Manufacturer"),
        template: template(&db),
        everybody: match get("ALLUSERS").as_str() {
            "1" => Some(true),
            // 2: it asks, or goes by the rights of whoever installs it.
            "2" if get("MSIINSTALLPERUSER") == "1" => Some(false),
            "2" => None,
            _ => Some(false),
        },
        about: get("ARPCOMMENTS"),
        link: [get("ARPURLINFOABOUT"), get("ARPHELPLINK")].into_iter().find(|l| !l.is_empty()).unwrap_or_default(),
        features: names("SELECT `Title` FROM `Feature`"),
        services: names("SELECT `Name` FROM `ServiceInstall`"),
        shortcuts: names("SELECT `Name` FROM `Shortcut`"),
        files,
        count,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Any installer: `SMOOTH_MSI=C:\\a.msi cargo test -p smooth-platform -- --ignored --nocapture an_installer`.
    #[test]
    #[ignore = "needs a file"]
    fn an_installer() {
        let p = read(&std::env::var("SMOOTH_MSI").unwrap(), 5).unwrap();
        println!("{p:#?}\n{}", p.markdown(|n| format!("{n} B")));
        assert!(!p.name.is_empty() && p.count > 0 && p.files.len() <= 5);
    }
    #[test]
    fn what_is_none() {
        assert_eq!(read(r"C:\nowhere\none.msi", 5), None);
    }
}
