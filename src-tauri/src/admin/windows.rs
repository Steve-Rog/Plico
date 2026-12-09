//! Windows side of the administrator launch: reads the process token, registers, runs and deletes
//! the elevated-launch scheduled tasks, falls back to a UAC prompt, and elevates at startup when
//! the setting asks for it (read before Tauri starts).

use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Deserialize;

use super::task_xml::{
    scheduled_task_for_args, scheduled_task_xml, task_arguments, ADMIN_RESTARTED_ARG,
    LOGIN_TASK_NAME, TASK_NAME,
};
use crate::core::windows_args;
use crate::core::{AppError, Result};

/// The task created by earlier versions with the `schtasks /Create` defaults.
///
/// The uninstaller deletes this task, [`TASK_NAME`] and [`LOGIN_TASK_NAME`]: keep
/// `windows/hooks.nsh` in step.
const PREVIOUS_TASK_NAME: &str = "PlicoAdmin";
const LEGACY_TASK_NAME: &str = "EcoPasteAdmin";
const CREATE_NO_WINDOW: u32 = 0x08000000;
const SETTINGS_FILENAME: &str = "settings.json";
const STORAGE_MANIFEST_FILENAME: &str = "storage.json";
const DEV_ENV_DIR: &str = "dev";
const PROD_ENV_DIR: &str = "prod";

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlySettings {
    general: EarlyGeneral,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct EarlyGeneral {
    run_as_admin: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageManifest {
    data_dir: PathBuf,
    environment: String,
    version: u16,
}

pub fn is_running_as_admin() -> bool {
    process_elevation().unwrap_or_default()
}

/// Reads elevation without treating a failed token query as an unelevated process.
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

pub fn is_scheduled_task_ready() -> bool {
    [TASK_NAME, LOGIN_TASK_NAME]
        .into_iter()
        .all(|name| is_scheduled_task_exists(name) && is_scheduled_task_path_valid(name))
}

pub fn sync_scheduled_task(configured: bool) {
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

pub fn launch_elevated_current_process() -> Result<()> {
    if try_launch_elevated_current_process() {
        return Ok(());
    }

    Err(AppError::Other(anyhow::anyhow!(
        "administrator permission request was cancelled or failed"
    )))
}

pub fn handle_startup_auto_elevation() {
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

/// A Plico already running, as seen by this process.
enum RunningInstance {
    /// The single-instance plugin can hand it this launch's arguments.
    Reachable,
    /// Elevated while this process is not: its single-instance mutex cannot be opened.
    Unreachable,
}

/// Looks for the single-instance plugin's mutex (`<identifier>-sim`).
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

fn is_scheduled_task_exists(name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Query", "/TN", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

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

/// The SID of the user running this process, as a string (`S-1-5-21-…`).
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

fn delete_scheduled_task() -> Result<()> {
    delete_task(TASK_NAME);
    delete_task(LOGIN_TASK_NAME);
    delete_task(PREVIOUS_TASK_NAME);
    Ok(())
}

fn run_via_scheduled_task(name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args(["/Run", "/TN", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    matches!(output, Ok(output) if output.status.success())
}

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

fn has_admin_restart_marker() -> bool {
    std::env::args().any(|arg| arg == ADMIN_RESTARTED_ARG)
}

fn restart_args() -> Vec<String> {
    let mut args = std::env::args()
        .skip(1)
        .filter(|arg| arg != ADMIN_RESTARTED_ARG)
        .collect::<Vec<_>>();
    args.push(ADMIN_RESTARTED_ARG.to_owned());
    args
}

fn env_dir() -> &'static str {
    if cfg!(dev) {
        DEV_ENV_DIR
    } else {
        PROD_ENV_DIR
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
