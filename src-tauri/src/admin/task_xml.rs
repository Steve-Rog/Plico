//! The elevated-launch scheduled tasks as data: their names, the fixed arguments each starts Plico
//! with, which task can relaunch a given command line, and the task XML. Pure, so it is tested on
//! every platform; `windows.rs` registers and runs the tasks.

pub(super) const ADMIN_RESTARTED_ARG: &str = "--plico-admin-restarted";
/// The elevated-launch task for a plain launch, created from XML so it also starts on battery and
/// has no run-time limit. It has its own name: a task under the previous name may keep the
/// `schtasks /Create` defaults (AC power only, stopped after 3 days), and running it on battery
/// does nothing.
pub(super) const TASK_NAME: &str = "PlicoAdminLaunch";
/// The elevated-launch task for the login item: `schtasks /Run` cannot pass arguments, so this
/// task keeps `--auto-launch`, which an instance that loses the single-instance race needs to
/// exit without opening Preferences.
pub(super) const LOGIN_TASK_NAME: &str = "PlicoAdminLogin";

/// The elevated-launch task definition: on demand only, for the current user at the highest run
/// level, with none of the `schtasks /Create` defaults that would stop Plico (AC power only,
/// stopped after 3 days, below-normal priority, a second run ignored while one is running).
pub(super) fn scheduled_task_xml(exe: &str, user_sid: &str, arguments: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Plico as administrator without a User Account Control prompt.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{user_sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <Arguments>{arguments}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        user_sid = xml_escape(user_sid),
        command = xml_escape(exe),
        arguments = xml_escape(arguments),
    )
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// The task that relaunches these arguments elevated, if one can: `schtasks /Run` passes no
/// arguments, so each task carries its own fixed ones. Any other argument, such as a backup file
/// to open, needs the UAC launch that keeps it.
pub(super) fn scheduled_task_for_args(args: &[String]) -> Option<&'static str> {
    let auto_launch = crate::autostart::AUTO_LAUNCH_ARG;
    if !args
        .iter()
        .all(|arg| arg == ADMIN_RESTARTED_ARG || arg == auto_launch)
    {
        return None;
    }

    if args.iter().any(|arg| arg == auto_launch) {
        return Some(LOGIN_TASK_NAME);
    }

    Some(TASK_NAME)
}

/// The fixed arguments a task starts Plico with.
pub(super) fn task_arguments(name: &str) -> String {
    if name == LOGIN_TASK_NAME {
        return format!(
            "{} {ADMIN_RESTARTED_ARG}",
            crate::autostart::AUTO_LAUNCH_ARG
        );
    }

    ADMIN_RESTARTED_ARG.to_owned()
}

/// Whether an existing task should go rather than stay. Plico keeps a task only while the setting
/// is on, the executable is protected and the task starts it (`starts_this_exe`, asked last: it
/// runs `schtasks`). Any other task is left over or unsafe: non-administrators can change what it
/// starts, so any process of the user could replace that and run the task to get administrator
/// rights without a prompt. EcoPaste's task (`legacy`) always goes: Plico never runs it.
pub(super) fn task_stale(
    legacy: bool,
    configured: bool,
    executable_protected: bool,
    starts_this_exe: impl FnOnce() -> bool,
) -> bool {
    legacy || !configured || !executable_protected || !starts_this_exe()
}

/// An action of a registered task, as the Task Scheduler stored it.
#[derive(Debug)]
pub(super) enum TaskAction {
    Exec {
        command: String,
        arguments: String,
        working_directory: String,
    },
    /// Any other kind (e-mail, message box, COM handler).
    Other,
}

/// Whether a registered task does only what Plico asked for: exactly one action, which starts
/// `exe` with `arguments`, in no particular working directory (the definition sets none).
pub(super) fn task_actions_match(actions: &[TaskAction], exe: &str, arguments: &str) -> bool {
    match actions {
        [TaskAction::Exec {
            command,
            arguments: stored_arguments,
            working_directory,
        }] => command == exe && stored_arguments == arguments && working_directory.is_empty(),
        _ => false,
    }
}

/// The `cmd.exe` arguments that delete the tasks `names` in one elevated run, so one User Account
/// Control prompt covers them all. `/d` skips the user's `AutoRun` commands, which would otherwise
/// run elevated too; `schtasks` by its full path, as cmd looks in the current folder first. The
/// outer quotes are the pair `/c` strips when the line holds more than two.
pub(super) fn elevated_delete_arguments(schtasks: &str, names: &[&str]) -> String {
    let commands = names
        .iter()
        .map(|name| format!(r#""{schtasks}" /Delete /TN "{name}" /F"#))
        .collect::<Vec<_>>()
        .join(" & ");

    format!(r#"/d /c "{commands}""#)
}

#[cfg(test)]
mod tests {
    use super::{
        elevated_delete_arguments, scheduled_task_for_args, scheduled_task_xml, task_actions_match,
        task_arguments, task_stale, xml_escape, TaskAction, LOGIN_TASK_NAME, TASK_NAME,
    };

    const EXE: &str = r"C:\Program Files\Plico\Plico.exe";

    fn exec(command: &str, arguments: &str, working_directory: &str) -> TaskAction {
        TaskAction::Exec {
            command: command.to_owned(),
            arguments: arguments.to_owned(),
            working_directory: working_directory.to_owned(),
        }
    }

    #[test]
    fn registered_task_matches_only_its_one_plico_action() {
        let args = "--plico-admin-restarted";

        assert!(task_actions_match(&[exec(EXE, args, "")], EXE, args));
        assert!(!task_actions_match(&[], EXE, args));
        assert!(!task_actions_match(&[TaskAction::Other], EXE, args));
        assert!(!task_actions_match(
            &[exec(EXE, args, ""), exec(EXE, args, "")],
            EXE,
            args
        ));
        assert!(!task_actions_match(
            &[exec(EXE, args, ""), TaskAction::Other],
            EXE,
            args
        ));
    }

    #[test]
    fn registered_task_with_another_command_does_not_match() {
        let args = "--plico-admin-restarted";

        assert!(!task_actions_match(
            &[exec(r"C:\Users\u\AppData\Local\Temp\evil.exe", args, "")],
            EXE,
            args
        ));
        assert!(!task_actions_match(
            &[exec(EXE, "--plico-admin-restarted --load evil", "")],
            EXE,
            args
        ));
        assert!(!task_actions_match(
            &[exec(EXE, args, r"C:\Users\u")],
            EXE,
            args
        ));
    }

    #[test]
    fn a_task_stays_only_when_on_protected_and_starting_this_exe() {
        assert!(!task_stale(false, true, true, || true));
        assert!(task_stale(false, true, true, || false));
        assert!(task_stale(false, true, false, || true));
        assert!(task_stale(false, false, true, || true));
        assert!(task_stale(true, true, true, || true));
    }

    #[test]
    fn the_task_path_is_read_only_when_it_decides() {
        let unreachable = || -> bool { panic!("schtasks must not run") };

        assert!(task_stale(false, false, true, unreachable));
        assert!(task_stale(false, true, false, unreachable));
        assert!(task_stale(true, true, true, unreachable));
    }

    #[test]
    fn elevated_delete_runs_one_schtasks_per_task() {
        let schtasks = r"C:\Windows\System32\schtasks.exe";

        assert_eq!(
            elevated_delete_arguments(schtasks, &[TASK_NAME, LOGIN_TASK_NAME]),
            concat!(
                r#"/d /c ""C:\Windows\System32\schtasks.exe" /Delete /TN "PlicoAdminLaunch" /F"#,
                r#" & "C:\Windows\System32\schtasks.exe" /Delete /TN "PlicoAdminLogin" /F""#,
            )
        );
        assert_eq!(
            elevated_delete_arguments(schtasks, &["PlicoAdmin"]),
            r#"/d /c ""C:\Windows\System32\schtasks.exe" /Delete /TN "PlicoAdmin" /F""#
        );
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn plain_launch_uses_the_plain_task() {
        assert_eq!(scheduled_task_for_args(&args(&[])), Some(TASK_NAME));
        assert_eq!(
            scheduled_task_for_args(&args(&["--plico-admin-restarted"])),
            Some(TASK_NAME)
        );
    }

    #[test]
    fn login_launch_uses_the_task_that_keeps_auto_launch() {
        assert_eq!(
            scheduled_task_for_args(&args(&["--auto-launch"])),
            Some(LOGIN_TASK_NAME)
        );
        assert_eq!(
            task_arguments(LOGIN_TASK_NAME),
            "--auto-launch --plico-admin-restarted"
        );
        assert_eq!(task_arguments(TASK_NAME), "--plico-admin-restarted");
    }

    #[test]
    fn no_task_when_arguments_must_be_kept() {
        assert_eq!(
            scheduled_task_for_args(&args(&[r"C:\Users\me\backup.plicobak"])),
            None
        );
        assert_eq!(
            scheduled_task_for_args(&args(&["--auto-launch", "--other"])),
            None
        );
    }

    #[test]
    fn task_xml_lifts_schtasks_defaults() {
        let xml = scheduled_task_xml(
            r"C:\Program Files\Plico\Plico.exe",
            "S-1-5-21-1-2-3-1001",
            "--auto-launch --plico-admin-restarted",
        );

        assert!(xml.contains("<UserId>S-1-5-21-1-2-3-1001</UserId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains(r"<Command>C:\Program Files\Plico\Plico.exe</Command>"));
        assert!(xml.contains("<Arguments>--auto-launch --plico-admin-restarted</Arguments>"));
    }

    #[test]
    fn task_xml_escapes_the_path() {
        let xml = scheduled_task_xml(
            r"D:\Tom & Jerry's <apps>\Plico.exe",
            "S-1-5-21-1",
            "--plico-admin-restarted",
        );

        assert!(
            xml.contains(r"<Command>D:\Tom &amp; Jerry&apos;s &lt;apps&gt;\Plico.exe</Command>")
        );
        assert_eq!(xml_escape(r#"a"b"#), "a&quot;b");
    }
}
