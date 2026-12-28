//! Being there as soon as the user has signed in.
//!
//! What is under `Run` in the registry has to wait: Explorer starts those programs one after the other, and only once the
//! computer has calmed down. A task of the Task Scheduler with the signing in as its trigger does not stand in that queue, and
//! everybody may have one for themselves without being an administrator.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;

fn folder() -> Result<ITaskFolder> {
    unsafe {
        // Whoever calls this may have done so already, in one way or the other; both will do.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        s.Connect(&none, &none, &none, &none)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
fn name() -> BSTR {
    BSTR::from(smooth_core::startup::name(&std::env::var("USERNAME").unwrap_or_default()))
}

/// The program the task starts, if there is one and it is switched on.
pub fn program() -> Option<String> {
    unsafe {
        let t = folder().ok()?.GetTask(&name()).ok()?;
        if !t.Enabled().ok()?.as_bool() {
            return None;
        }
        let a: IExecAction = t.Definition().ok()?.Actions().ok()?.get_Item(1).ok()?.cast().ok()?;
        let mut path = BSTR::new();
        a.Path(&mut path).ok()?;
        Some(path.to_string())
    }
}
/// Start `program` with `argument` whenever this user signs in, instead of whatever the task did before.
pub fn add(program: &str, argument: &str) -> Result<()> {
    let sid = crate::look::sid().ok_or_else(Error::from_thread)?;
    let text = smooth_core::startup::task(&sid, program, argument);
    let none = VARIANT::default();
    unsafe { folder()?.RegisterTask(&name(), &BSTR::from(text), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)? };
    Ok(())
}
pub fn remove() -> Result<()> {
    match unsafe { folder()?.DeleteTask(&name(), 0) } {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        r => r,
    }
}
