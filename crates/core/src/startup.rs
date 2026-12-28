//! The task that starts the bar when its user signs in, as the Task Scheduler of Windows wants it described.

/// What the task is called. There is one list for everybody who uses the computer, so each needs one of their own.
pub fn name(user: &str) -> String {
    let user: String = user.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    match user.trim() {
        "" => crate::APP.into(),
        u => format!("{} ({u})", crate::APP),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `sid`: whose signing in it waits for. `program` is started with `argument`.
///
/// Left alone, Windows would start it with a low priority, not on battery, and end it after three days.
pub fn task(sid: &str, program: &str, argument: &str) -> String {
    let folder = program.rsplit_once('\\').map_or("", |p| p.0);
    let [sid, program, argument, folder] = [sid, program, argument, folder].map(escape);
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Author>{app}</Author><Description>Starts {app} right after signing in. Switch it off in the settings of {app}.</Description></RegistrationInfo>
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings>
<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
<Priority>4</Priority>
</Settings>
<Actions Context="Author"><Exec><Command>{program}</Command><Arguments>{argument}</Arguments><WorkingDirectory>{folder}</WorkingDirectory></Exec></Actions>
</Task>"#,
        app = crate::APP
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everybody_has_a_task_of_their_own() {
        assert_eq!(name("fedde"), "Smooth (fedde)");
        assert_eq!(name(r"OFFICE\ada"), "Smooth (OFFICE_ada)");
        assert_eq!(name(" "), "Smooth");
    }
    #[test]
    fn the_task_is_xml_whatever_the_folder_is_called() {
        let program = r"C:\Users\Tom & Ada <3\Smooth\smooth.exe";
        let text = task("S-1-5-21-1", program, "--start");
        let doc = roxmltree::Document::parse(&text).unwrap();
        let of = |tag: &str| doc.descendants().filter(|n| n.tag_name().name() == tag).filter_map(|n| n.text()).collect::<Vec<_>>();
        assert_eq!((of("Command"), of("Arguments")), (vec![program], vec!["--start"]));
        assert_eq!(of("WorkingDirectory"), [r"C:\Users\Tom & Ada <3\Smooth"]);
        assert_eq!(of("UserId"), ["S-1-5-21-1"; 2]);
        assert_eq!((of("Priority"), of("ExecutionTimeLimit")), (vec!["4"], vec!["PT0S"]));
        assert_eq!((of("DisallowStartIfOnBatteries"), of("StopIfGoingOnBatteries")), (vec!["false"], vec!["false"]));
    }
}
