//! Windows administrator launch support.
//!
//! The persistent setting records intent. The current process token remains the
//! source of truth for whether the app is actually elevated.

#[cfg(target_os = "windows")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
use anyhow::Context;
#[cfg(target_os = "windows")]
use serde::Deserialize;

#[cfg(target_os = "windows")]
use crate::core::windows_args;
use crate::core::{AppError, Result};

#[cfg(any(target_os = "windows", test))]
const ADMIN_RESTARTED_ARG: &str = "--plico-admin-restarted";
/// The elevated-launch task for a plain launch, created from XML so it also starts on battery and
/// has no run-time limit. It has its own name: a task under the previous name may keep the
/// `schtasks /Create` defaults (AC power only, stopped after 3 days), and running it on battery
/// does nothing.
#[cfg(any(target_os = "windows", test))]
const TASK_NAME: &str = "PlicoAdminLaunch";
/// The elevated-launch task for the login item: `schtasks /Run` cannot pass arguments, so this
/// task keeps `--auto-launch`, which an instance that loses the single-instance race needs to
/// exit without opening Preferences.
#[cfg(any(target_os = "windows", test))]
const LOGIN_TASK_NAME: &str = "PlicoAdminLogin";
/// The task created by earlier versions with the `schtasks /Create` defaults.
///
/// The uninstaller deletes this task and the two above: keep `windows/hooks.nsh` in step.
#[cfg(target_os = "windows")]
const PREVIOUS_TASK_NAME: &str = "PlicoAdmin";
#[cfg(target_os = "windows")]
const LEGACY_TASK_NAME: &str = "EcoPasteAdmin";
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;
#[cfg(target_os = "windows")]
const SETTINGS_FILENAME: &str = "settings.json";
#[cfg(target_os = "windows")]
const STORAGE_MANIFEST_FILENAME: &str = "storage.json";
#[cfg(target_os = "windows")]
const DEV_ENV_DIR: &str = "dev";
#[cfg(target_os = "windows")]
const PROD_ENV_DIR: &str = "prod";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLaunchStatus {
    pub configured: bool,
    pub running_as_admin: bool,
    pub task_ready: bool,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlySettings {
    general: EarlyGeneral,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlyGeneral {
    run_as_admin: bool,
}

#[cfg(target_os = "windows")]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageManifest {
    data_dir: PathBuf,
    environment: String,
    version: u16,
}

pub fn status(configured: bool) -> AdminLaunchStatus {
    AdminLaunchStatus {
        configured,
        running_as_admin: is_running_as_admin(),
        task_ready: is_scheduled_task_ready(),
    }
}

#[cfg(target_os = "windows")]
pub fn is_running_as_admin() -> bool {
    process_elevation().unwrap_or_default()
}

/// Reads elevation without treating a failed token query as an unelevated process.
#[cfg(target_os = "windows")]
pub(crate) fn process_elevation() -> windows::core::Result<bool> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token_handle = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token_handle)?;

        let mut elevation = TOKEN_ELEVATION::default();
        let mut return_length = 0_u32;
        let result = GetTokenInformation(
            token_handle,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_length,
        );

        let _ = CloseHandle(token_handle);

        result.map(|()| elevation.TokenIsElevated != 0)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_running_as_admin() -> bool {
    false
}

pub fn is_scheduled_task_ready() -> bool {
    #[cfg(target_os = "windows")]
    {
        [TASK_NAME, LOGIN_TASK_NAME]
            .into_iter()
            .all(|name| is_scheduled_task_exists(name) && is_scheduled_task_path_valid(name))
    }

    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn sync_scheduled_task(configured: bool) {
    #[cfg(target_os = "windows")]
    {
        if configured && is_running_as_admin() {
            if let Err(err) = create_scheduled_task() {
                log::warn!("sync admin scheduled task failed: {err}");
            }
            return;
        }

        if !configured && is_running_as_admin() {
            if let Err(err) = delete_scheduled_task() {
                log::warn!("delete admin scheduled task failed: {err}");
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = configured;
    }
}

pub fn launch_elevated_current_process() -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        if try_launch_elevated_current_process() {
            return Ok(());
        }

        Err(AppError::Other(anyhow::anyhow!(
            "administrator permission request was cancelled or failed"
        )))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::Other(anyhow::anyhow!(
            "administrator launch is only available on Windows"
        )))
    }
}

pub fn handle_startup_auto_elevation() {
    #[cfg(target_os = "windows")]
    {
        if cfg!(debug_assertions) {
            return;
        }

        let configured = early_run_as_admin_enabled().unwrap_or(false);

        // A plico:// link (update notification, or any page) never asks for administrator rights.
        // A running Plico this process can reach gets the link from the single-instance plugin.
        // An elevated one cannot be reached (its window and mutex are off limits): without this
        // check the launch would start a second Plico. Checked before `configured`: "Restart as
        // administrator" elevates without the setting.
        let args = std::env::args_os()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        if crate::update_notice::is_link_launch(&args) && !is_running_as_admin() {
            match running_instance() {
                Some(RunningInstance::Reachable) => return,
                Some(RunningInstance::Unreachable) => std::process::exit(0),
                None if configured => std::process::exit(0),
                None => return,
            }
        }

        if !configured {
            return;
        }

        // Already elevated: the tasks are refreshed in setup, once the log is installed.
        if is_running_as_admin() {
            return;
        }

        if has_admin_restart_marker() {
            return;
        }

        if try_launch_elevated_current_process() {
            std::process::exit(0);
        }
    }
}

/// A Plico already running, as seen by this process.
#[cfg(target_os = "windows")]
enum RunningInstance {
    /// The single-instance plugin can hand it this launch's arguments.
    Reachable,
    /// Elevated while this process is not: its single-instance mutex cannot be opened.
    Unreachable,
}

/// Looks for the single-instance plugin's mutex (`<identifier>-sim`).
#[cfg(target_os = "windows")]
fn running_instance() -> Option<RunningInstance> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, BOOL, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

    // `tauri-plugin-single-instance` names it after `identifier` in tauri.conf.json.
    let name = HSTRING::from("app.plico-sim");
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, BOOL::from(false), &name) } {
        Ok(handle) => {
            let _ = unsafe { CloseHandle(handle) };
            Some(RunningInstance::Reachable)
        }
        Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            Some(RunningInstance::Unreachable)
        }
        Err(_) => None,
    }
}

#[cfg(target_os = "windows")]
fn is_scheduled_task_exists(name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Query", "/TN", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

#[cfg(target_os = "windows")]
fn is_scheduled_task_path_valid(name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let current_exe = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().to_lowercase(),
        Err(_) => return false,
    };
    let output = Command::new("schtasks")
        .args(["/Query", "/TN", name, "/FO", "LIST", "/V"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(output) = output else {
        return false;
    };
    if !output.status.success() {
        return false;
    }

    String::from_utf8_lossy(&output.stdout)
        .to_lowercase()
        .contains(&current_exe)
}

/// Creates (or replaces) the elevated-launch tasks, then removes the task under its previous
/// name. Needs an elevated process.
#[cfg(target_os = "windows")]
fn create_scheduled_task() -> Result<()> {
    let exe = std::env::current_exe().context("failed to resolve current executable")?;
    let exe = exe.to_string_lossy();
    let user_sid = current_user_sid()?;

    for name in [TASK_NAME, LOGIN_TASK_NAME] {
        let xml = scheduled_task_xml(&exe, &user_sid, &task_arguments(name));
        create_task_from_xml(name, &xml)?;
    }

    delete_task(PREVIOUS_TASK_NAME);
    Ok(())
}

/// Registers one task from its XML definition with `schtasks /Create /XML`.
#[cfg(target_os = "windows")]
fn create_task_from_xml(name: &str, xml: &str) -> Result<()> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    // schtasks reads the definition only from a file; UTF-16 with a BOM, as the XML declares.
    let mut file = tempfile::Builder::new()
        .prefix("plico-admin-task-")
        .suffix(".xml")
        .tempfile()
        .context("failed to create administrator launch task file")?;
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    file.write_all(&bytes)
        .and_then(|()| file.flush())
        .context("failed to write administrator launch task file")?;
    // Close the handle before schtasks opens the file; the path still deletes it on drop.
    let path = file.into_temp_path();

    let output = Command::new("schtasks")
        .arg("/Create")
        .args(["/TN", name, "/XML"])
        .arg(&path)
        .arg("/F")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("failed to create administrator launch task")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Other(anyhow::anyhow!(
            "failed to create administrator launch task: {stderr}"
        )));
    }

    Ok(())
}

/// The elevated-launch task definition: on demand only, for the current user at the highest run
/// level, with none of the `schtasks /Create` defaults that would stop Plico (AC power only,
/// stopped after 3 days, below-normal priority, a second run ignored while one is running).
#[cfg(any(target_os = "windows", test))]
fn scheduled_task_xml(exe: &str, user_sid: &str, arguments: &str) -> String {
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

#[cfg(any(target_os = "windows", test))]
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

/// The SID of the user running this process, as a string (`S-1-5-21-…`).
#[cfg(target_os = "windows")]
fn current_user_sid() -> Result<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .context("failed to open the process token")?;

        // The first call only reports the size; it fails by design.
        let mut size = 0_u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
        if size == 0 {
            let _ = CloseHandle(token);
            return Err(AppError::Other(anyhow::anyhow!(
                "failed to read the size of the process user"
            )));
        }
        // u64 storage keeps the buffer aligned for TOKEN_USER.
        let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
        let result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size,
            &mut size,
        );
        let _ = CloseHandle(token);
        result.context("failed to read the process user")?;

        let token_user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut sid_string = PWSTR::null();
        ConvertSidToStringSidW(token_user.User.Sid, &mut sid_string)
            .context("failed to convert the user SID")?;
        let sid = sid_string.to_string();
        // windows 0.52 reports the NULL that LocalFree returns on success as an error.
        let _ = LocalFree(HLOCAL(sid_string.0.cast()));

        let sid = sid.context("user SID is not valid UTF-16")?;
        Ok(sid)
    }
}

/// Deletes a scheduled task by name. Best effort: also the case when it does not exist.
#[cfg(target_os = "windows")]
fn delete_task(name: &str) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    match Command::new("schtasks")
        .args(["/Delete", "/TN", name, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(output) if output.status.success() => {}
        // Also the case when the task does not exist.
        Ok(output) => log::info!(
            "task {name} not deleted: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        Err(err) => log::warn!("failed to run schtasks to delete task {name}: {err}"),
    }
}

/// Deletes the elevated-launch task the app created under its previous name, so it cannot start
/// the old executable. Best effort.
#[cfg(target_os = "windows")]
pub fn remove_legacy_scheduled_task() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    match Command::new("schtasks")
        .args(["/Delete", "/TN", LEGACY_TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            // Also the case when the task does not exist; an elevated task needs an elevated
            // process to be deleted, so a normal launch cannot remove it.
            log::info!(
                "legacy administrator launch task not deleted: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Err(err) => log::warn!("failed to delete legacy administrator launch task: {err}"),
    }
}

#[cfg(target_os = "windows")]
fn delete_scheduled_task() -> Result<()> {
    delete_task(TASK_NAME);
    delete_task(LOGIN_TASK_NAME);
    delete_task(PREVIOUS_TASK_NAME);
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_via_scheduled_task(name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Run", "/TN", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

#[cfg(target_os = "windows")]
fn try_launch_elevated_current_process() -> bool {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let Some(name) = scheduled_task_for_args(&args) {
        if is_scheduled_task_exists(name)
            && is_scheduled_task_path_valid(name)
            && run_via_scheduled_task(name)
        {
            return true;
        }
    }

    try_launch_with_uac()
}

#[cfg(target_os = "windows")]
fn try_launch_with_uac() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let params = restart_args()
        .into_iter()
        .map(|arg| windows_args::quote_arg(&arg))
        .collect::<Vec<_>>()
        .join(" ");

    let operation = wide_null("runas");
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params = wide_null(&params);

    unsafe {
        let result = ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR(std::ptr::null()),
            SW_SHOWNORMAL,
        );

        result.0 as usize > 32
    }
}

#[cfg(target_os = "windows")]
fn early_run_as_admin_enabled() -> Result<bool> {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return Ok(false);
    };

    let bootstrap = PathBuf::from(base)
        .join(crate::core::APP_IDENTIFIER)
        .join(env_dir());
    let data_dir = early_data_dir(&bootstrap)?;
    let settings_path = data_dir.join("config").join(SETTINGS_FILENAME);
    if !settings_path.exists() {
        return Ok(false);
    }

    let content = std::fs::read_to_string(&settings_path)
        .with_context(|| format!("failed to read early settings at {settings_path:?}"))?;
    let settings: EarlySettings =
        serde_json::from_str(&content).context("failed to parse early settings")?;

    Ok(settings.general.run_as_admin)
}

#[cfg(target_os = "windows")]
fn early_data_dir(bootstrap: &Path) -> Result<PathBuf> {
    let default = bootstrap.to_path_buf();
    let manifest_path = bootstrap.join(STORAGE_MANIFEST_FILENAME);
    if !manifest_path.exists() {
        return Ok(default);
    }

    let content = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("failed to read storage manifest at {manifest_path:?}"))?;
    let manifest: StorageManifest =
        serde_json::from_str(&content).context("failed to parse storage manifest")?;
    if manifest.version != 1 || manifest.environment != env_dir() || !manifest.data_dir.exists() {
        return Ok(default);
    }

    Ok(manifest.data_dir)
}

/// The task that relaunches these arguments elevated, if one can: `schtasks /Run` passes no
/// arguments, so each task carries its own fixed ones. Any other argument, such as a backup file
/// to open, needs the UAC launch that keeps it.
#[cfg(any(target_os = "windows", test))]
fn scheduled_task_for_args(args: &[String]) -> Option<&'static str> {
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
#[cfg(any(target_os = "windows", test))]
fn task_arguments(name: &str) -> String {
    if name == LOGIN_TASK_NAME {
        return format!(
            "{} {ADMIN_RESTARTED_ARG}",
            crate::autostart::AUTO_LAUNCH_ARG
        );
    }

    ADMIN_RESTARTED_ARG.to_owned()
}

#[cfg(target_os = "windows")]
fn has_admin_restart_marker() -> bool {
    std::env::args().any(|arg| arg == ADMIN_RESTARTED_ARG)
}

#[cfg(target_os = "windows")]
fn restart_args() -> Vec<String> {
    let mut args = std::env::args()
        .skip(1)
        .filter(|arg| arg != ADMIN_RESTARTED_ARG)
        .collect::<Vec<_>>();
    args.push(ADMIN_RESTARTED_ARG.to_owned());
    args
}

#[cfg(target_os = "windows")]
fn env_dir() -> &'static str {
    if cfg!(dev) {
        DEV_ENV_DIR
    } else {
        PROD_ENV_DIR
    }
}

#[cfg(target_os = "windows")]
fn wide_null(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        scheduled_task_for_args, scheduled_task_xml, task_arguments, xml_escape, LOGIN_TASK_NAME,
        TASK_NAME,
    };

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
