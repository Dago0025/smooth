//! Showing folders, in Explorer or in the file manager chosen instead of it.
use smooth_core::config::FileManager;
use smooth_platform::util;
use std::path::Path;
use std::process::Command;

/// Open anything; a folder in the file manager.
pub fn open(target: &str, with: Option<&FileManager>) {
    // Not only what has the form of a path is one: `shell:` and `ms-settings:` go to Windows.
    let folder = with.filter(|_| Path::new(target).is_absolute() && Path::new(target).is_dir());
    if !folder.is_some_and(|f| start(f, target, target)) {
        util::open(target);
    }
}
/// Show a file where it is.
pub fn reveal(path: &str, with: Option<&FileManager>) {
    let dir = Path::new(path).parent().map(|d| d.to_string_lossy().into_owned());
    if !with.zip(dir).is_some_and(|(f, d)| start(f, &d, path)) {
        util::reveal(path);
    }
}
/// `false` if it could not be started. All of them open the folder they are given; Arke can also be told which file to select.
fn start(f: &FileManager, folder: &str, item: &str) -> bool {
    if !Path::new(&f.program).is_file() {
        return false;
    }
    util::earn_foreground();
    let mut c = Command::new(&f.program);
    if util::file_stem(&f.program).to_lowercase().starts_with("arke") {
        c.args(["--api", &serde_json::json!({ "v": 1, "cmd": "open", "path": item }).to_string()]);
    } else {
        c.arg(folder);
    }
    c.spawn().is_ok()
}
