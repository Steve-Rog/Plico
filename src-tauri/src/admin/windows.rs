//! Windows side of the administrator launch: reads the process token, registers, runs and deletes
//! the elevated-launch scheduled tasks, falls back to a UAC prompt, and elevates at startup when
//! the setting asks for it (read before Tauri starts).

use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Deserialize;

use super::exe_trust::{
    drive_root, is_protected, without_verbatim_prefix, Ace, AceKind, ObjectSecurity, PathRole,
};
use super::task_xml::{
    elevated_delete_arguments, scheduled_task_for_args, scheduled_task_xml, task_arguments,
    task_stale, ADMIN_RESTARTED_ARG, LOGIN_TASK_NAME, TASK_NAME,
};
use super::AdminLaunchStatus;
use crate::core::windows_args;
use crate::core::{AppError, Result};
use crate::i18n::commands::Key as CommandKey;

/// The task created by earlier versions with the `schtasks /Create` defaults.
///
/// The uninstaller and installer delete this task, [`TASK_NAME`] and [`LOGIN_TASK_NAME`]: keep
/// `windows/hooks.nsh` in step.
const PREVIOUS_TASK_NAME: &str = "PlicoAdmin";
/// The elevated-launch task of EcoPaste, which Plico never runs.
const LEGACY_TASK_NAME: &str = "EcoPasteAdmin";
/// Every elevated-launch task Plico deletes, under all the names it and EcoPaste gave them.
const ADMIN_TASK_NAMES: [&str; 4] = [
    TASK_NAME,
    LOGIN_TASK_NAME,
    PREVIOUS_TASK_NAME,
    LEGACY_TASK_NAME,
];
/// How long to wait for the elevated `schtasks` runs once the prompt is accepted.
const ELEVATED_DELETE_TIMEOUT_MS: u32 = 30_000;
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

/// The administrator launch state Preferences shows. Blocking: runs `schtasks` up to eight times.
pub fn status(configured: bool) -> AdminLaunchStatus {
    let running_as_admin = is_running_as_admin();
    let exe = protected_task_executable();
    let existing = existing_tasks();
    let task_ready = exe.as_deref().is_some_and(|exe| {
        [TASK_NAME, LOGIN_TASK_NAME]
            .into_iter()
            .all(|name| existing.contains(&name) && is_scheduled_task_path_valid(name, exe))
    });
    let stale_tasks = !running_as_admin
        && existing
            .iter()
            .any(|name| is_task_stale(name, configured, exe.as_deref()));

    AdminLaunchStatus {
        configured,
        running_as_admin,
        task_ready,
        executable_protected: exe.is_some(),
        stale_tasks,
    }
}

/// Whether this process (not elevated) finds tasks that should go ([`task_stale`]). Blocking:
/// runs `schtasks` up to eight times.
pub fn has_stale_scheduled_tasks(configured: bool) -> bool {
    !stale_tasks(configured).is_empty()
}

/// The elevated-launch tasks that exist and should go ([`task_stale`]); none for an elevated
/// Plico, which deletes or replaces them itself in setup.
fn stale_tasks(configured: bool) -> Vec<&'static str> {
    if is_running_as_admin() {
        return Vec::new();
    }
    let existing = existing_tasks();
    if existing.is_empty() {
        return existing;
    }
    // Without the setting every task goes: no need for the folder checks.
    let exe = configured.then(protected_task_executable).flatten();

    existing
        .into_iter()
        .filter(|name| is_task_stale(name, configured, exe.as_deref()))
        .collect()
}

/// [`task_stale`] for the task `name`, given the executable [`protected_task_executable`]
/// returned.
fn is_task_stale(name: &str, configured: bool, exe: Option<&str>) -> bool {
    task_stale(name == LEGACY_TASK_NAME, configured, exe.is_some(), || {
        exe.is_some_and(|exe| is_scheduled_task_path_valid(name, exe))
    })
}

/// The elevated-launch tasks that exist, under any name Plico or EcoPaste gave them.
fn existing_tasks() -> Vec<&'static str> {
    ADMIN_TASK_NAMES
        .into_iter()
        .filter(|name| is_scheduled_task_exists(name))
        .collect()
}

/// Deletes the stale tasks ([`task_stale`]) with one elevated run, after the user accepts a User
/// Account Control prompt. Blocking: returns once that run ends. Nothing to do (no prompt) when
/// no task is stale. `owner` is the window the prompt belongs to (its raw `HWND`), so it comes
/// up in front.
///
/// The prompt elevates `cmd.exe` from the system folder, never Plico's own executable, which may
/// already have been replaced; and no task is run to clean up, for the same reason.
pub fn remove_stale_scheduled_tasks(configured: bool, owner: Option<isize>) -> Result<()> {
    let names = stale_tasks(configured);
    if names.is_empty() {
        return Ok(());
    }

    log::info!("deleting stale administrator launch tasks {names:?} through UAC");
    run_elevated_delete(&names, owner)?;

    let remaining = names
        .into_iter()
        .filter(|name| is_scheduled_task_exists(name))
        .collect::<Vec<_>>();
    if !remaining.is_empty() {
        log::warn!(
            "administrator launch tasks still there after the elevated delete: {remaining:?}"
        );
        return Err(AppError::user(CommandKey::AdminTasksRemoveFailed));
    }

    Ok(())
}

/// Runs `schtasks /Delete` for `names` in one elevated `cmd.exe` and waits for it to end.
fn run_elevated_delete(names: &[&str], owner: Option<isize>) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND, WAIT_OBJECT_0};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::System::Threading::WaitForSingleObject;
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let system = system_folder().map_err(|err| {
        log::warn!("elevated delete of the administrator launch tasks: {err:#}");
        AppError::user(CommandKey::AdminTasksRemoveFailed)
    })?;
    let cmd = system.join("cmd.exe");
    let schtasks = system.join("schtasks.exe");
    let params = elevated_delete_arguments(&schtasks.to_string_lossy(), names);

    let verb = wide_null("runas");
    let file = wide_null(&cmd.to_string_lossy());
    let params = wide_null(&params);
    let directory = wide_null(&system.to_string_lossy());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: HWND(owner.unwrap_or_default()),
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    // ShellExecuteEx may hand the verb to a shell extension: COM first, as its docs ask.
    // SAFETY: paired with CoUninitialize on this thread when it succeeds.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    // SAFETY: every string outlives the call and `info` is sized and filled as the API expects.
    let launched = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        // SAFETY: balances the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }

    if let Err(err) = launched {
        if err.code() == ERROR_CANCELLED.to_hresult() {
            log::info!("elevated delete of the administrator launch tasks declined");
            return Err(AppError::user(CommandKey::AdminTasksRemoveCancelled));
        }
        log::warn!("failed to start the elevated delete of the administrator launch tasks: {err}");
        return Err(AppError::user(CommandKey::AdminTasksRemoveFailed));
    }

    if info.hProcess.is_invalid() {
        return Ok(());
    }
    // SAFETY: `hProcess` was opened for this call (SEE_MASK_NOCLOSEPROCESS) and is closed once.
    unsafe {
        if WaitForSingleObject(info.hProcess, ELEVATED_DELETE_TIMEOUT_MS) != WAIT_OBJECT_0 {
            log::warn!("the elevated delete of the administrator launch tasks did not end in time");
        }
        let _ = CloseHandle(info.hProcess);
    }

    Ok(())
}

/// `schtasks.exe` from the system folder, without a console window. By its full path: a bare
/// name is looked up in Plico's own folder first, which non-administrators may be able to change.
fn schtasks() -> std::process::Command {
    use std::os::windows::process::CommandExt;

    let program = system_folder()
        .map(|dir| dir.join("schtasks.exe"))
        .unwrap_or_else(|err| {
            log::warn!("schtasks by its full path: {err:#}");
            PathBuf::from("schtasks")
        });
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// The system folder (`System32`), from the shell rather than `%SystemRoot%`, which any process
/// can set for the processes it starts.
fn system_folder() -> Result<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_System, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

    // SAFETY: the returned buffer is freed once, after it is copied.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_System, KF_FLAG_DEFAULT, None)
            .context("failed to find the system folder")?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        let text = text.context("system folder path is not valid UTF-16")?;
        Ok(PathBuf::from(text))
    }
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
            // The stale tasks notification: Preferences opens in this launch, not elevated, to
            // offer their removal (an elevated Plico deletes them by itself).
            None if crate::update_notice::is_admin_tasks_link(&args) => return,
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
    let output = schtasks().args(["/Query", "/TN", name]).output();

    matches!(output, Ok(output) if output.status.success())
}

/// Whether the task starts `exe`, the executable [`protected_task_executable`] returned.
fn is_scheduled_task_path_valid(name: &str, exe: &str) -> bool {
    let current_exe = exe.to_lowercase();
    let output = schtasks()
        .args(["/Query", "/TN", name, "/FO", "LIST", "/V"])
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
///
/// When non-administrators can change the executable, deletes the tasks instead, also those an
/// earlier version created: Plico then asks for elevation with a UAC prompt.
fn create_scheduled_task() -> Result<()> {
    let Some(exe) = protected_task_executable() else {
        log::warn!(
            "administrator launch tasks not created: the executable can be changed without \
             administrator rights"
        );
        return delete_scheduled_task();
    };
    let user_sid = current_user_sid()?;

    for name in [TASK_NAME, LOGIN_TASK_NAME] {
        let xml = scheduled_task_xml(&exe, &user_sid, &task_arguments(name));
        create_task_from_xml(name, &xml)?;
    }

    delete_task(PREVIOUS_TASK_NAME);
    delete_task(LEGACY_TASK_NAME);
    Ok(())
}

/// Registers one task from its XML definition with `schtasks /Create /XML`.
fn create_task_from_xml(name: &str, xml: &str) -> Result<()> {
    use std::io::Write;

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

    let output = schtasks()
        .arg("/Create")
        .args(["/TN", name, "/XML"])
        .arg(&path)
        .arg("/F")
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
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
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
        sid_to_string(token_user.User.Sid)
    }
}

/// A SID as a string (`S-1-…`).
///
/// # Safety
///
/// `sid` must point to a valid SID.
unsafe fn sid_to_string(sid: windows::Win32::Foundation::PSID) -> Result<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;

    let mut sid_string = PWSTR::null();
    ConvertSidToStringSidW(sid, &mut sid_string).context("failed to convert a SID")?;
    let text = sid_string.to_string();
    // windows 0.52 reports the NULL that LocalFree returns on success as an error.
    let _ = LocalFree(HLOCAL(sid_string.0.cast()));

    let text = text.context("SID is not valid UTF-16")?;
    Ok(text)
}

/// The executable the elevated-launch tasks start: this one, with links resolved so the check
/// covers the folders it really sits in. `None` when non-administrators can change it: any
/// process of the user can run the tasks, so it could replace the executable (or put a DLL next
/// to it) and get administrator rights without a prompt, as with a per-user install.
fn protected_task_executable() -> Option<String> {
    let exe = match std::env::current_exe().and_then(std::fs::canonicalize) {
        Ok(exe) => exe,
        Err(err) => {
            log::warn!("failed to resolve the current executable: {err}");
            return None;
        }
    };
    let exe = without_verbatim_prefix(&exe.to_string_lossy());

    // A network share is checked against the server's accounts, not this computer's.
    if !is_on_local_fixed_drive(&exe) {
        log::info!("{exe:?} is not on a local fixed drive");
        return None;
    }

    if !is_executable_protected(Path::new(&exe)) {
        return None;
    }

    Some(exe)
}

/// Whether the path is on a drive letter of a fixed disk of this computer (not a network or
/// removable drive, not a volume GUID path).
fn is_on_local_fixed_drive(path: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;

    const DRIVE_FIXED: u32 = 3;

    let Some(root) = drive_root(path) else {
        return false;
    };

    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_FIXED }
}

/// Whether only administrators can change the executable, its folder and every folder above it.
fn is_executable_protected(exe: &Path) -> bool {
    for (index, path) in exe.ancestors().enumerate() {
        let role = PathRole::of_ancestor(index);
        match read_object_security(path) {
            Ok(security) if is_protected(role, &security) => {}
            Ok(_) => {
                log::info!("{role:?} {path:?} can be changed without administrator rights");
                return false;
            }
            Err(err) => {
                log::info!("failed to read the permissions of {path:?}: {err}");
                return false;
            }
        }
    }

    true
}

/// The owner and DACL of a file or folder.
fn read_object_security(path: &Path) -> Result<ObjectSecurity> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL, PSID};
    use windows::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut owner = PSID::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();

    // SAFETY: `wide` is NUL-terminated and outlives the call; `owner` and `dacl` point into
    // `descriptor`, which stays allocated until the copy below is done.
    unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            &mut descriptor,
        )
        .context("failed to read the security descriptor")?;

        // Owner and DACL point into the descriptor: copy them out before freeing it.
        let security = copy_object_security(owner, dacl);
        let _ = LocalFree(HLOCAL(descriptor.0));
        security
    }
}

/// Copies the owner and the DACL entries out of a security descriptor.
///
/// # Safety
///
/// `owner` must point to a valid SID or be null, and `dacl` to a valid ACL or be null (a NULL
/// DACL).
unsafe fn copy_object_security(
    owner: windows::Win32::Foundation::PSID,
    dacl: *const windows::Win32::Security::ACL,
) -> Result<ObjectSecurity> {
    use windows::Win32::Foundation::PSID;
    use windows::Win32::Security::{GetAce, ACCESS_ALLOWED_ACE, ACE_HEADER, INHERIT_ONLY_ACE};

    const ACCESS_ALLOWED_ACE_TYPE: u8 = 0x0;
    const ACCESS_DENIED_ACE_TYPE: u8 = 0x1;
    const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 0x9;
    const ACCESS_DENIED_CALLBACK_ACE_TYPE: u8 = 0xA;

    if owner.0.is_null() {
        return Err(AppError::Other(anyhow::anyhow!("the object has no owner")));
    }
    let owner = sid_to_string(owner)?;
    if dacl.is_null() {
        return Ok(ObjectSecurity { owner, dacl: None });
    }

    let count = (*dacl).AceCount;
    let mut aces = Vec::with_capacity(usize::from(count));
    for index in 0..u32::from(count) {
        let mut ace = std::ptr::null_mut();
        GetAce(dacl, index, &mut ace).context("failed to read an access control entry")?;
        // SAFETY: GetAce returned an entry inside the ACL. Raw reads, not references: the SID
        // runs past the end of the fixed-size struct.
        let header = ace.cast::<ACE_HEADER>().read_unaligned();
        let kind = match header.AceType {
            ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => AceKind::Allow,
            ACCESS_DENIED_ACE_TYPE | ACCESS_DENIED_CALLBACK_ACE_TYPE => AceKind::Deny,
            _ => AceKind::Other,
        };
        let inherit_only = u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0;

        if kind == AceKind::Other {
            aces.push(Ace {
                kind,
                inherit_only,
                mask: 0,
                sid: String::new(),
            });
            continue;
        }

        // Allowed and denied entries, callback ones included, share this layout.
        let entry = ace.cast::<ACCESS_ALLOWED_ACE>();
        let mask = std::ptr::addr_of!((*entry).Mask).read_unaligned();
        let sid = PSID(std::ptr::addr_of_mut!((*entry).SidStart).cast());
        aces.push(Ace {
            kind,
            inherit_only,
            mask,
            sid: sid_to_string(sid)?,
        });
    }

    Ok(ObjectSecurity {
        owner,
        dacl: Some(aces),
    })
}

/// Deletes a scheduled task by name. Best effort: also the case when it does not exist.
fn delete_task(name: &str) {
    match schtasks().args(["/Delete", "/TN", name, "/F"]).output() {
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
    match schtasks()
        .args(["/Delete", "/TN", LEGACY_TASK_NAME, "/F"])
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
    for name in ADMIN_TASK_NAMES {
        delete_task(name);
    }
    Ok(())
}

fn run_via_scheduled_task(name: &str) -> bool {
    let output = schtasks().args(["/Run", "/TN", name]).output();

    matches!(output, Ok(output) if output.status.success())
}

fn try_launch_elevated_current_process() -> bool {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    // A task is run only for an executable that passes the check, never to clean up after one
    // that fails it: that one may already have been replaced.
    let task = scheduled_task_for_args(&args).zip(protected_task_executable());
    if let Some((name, exe)) = task {
        if is_scheduled_task_exists(name)
            && is_scheduled_task_path_valid(name, &exe)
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        is_executable_protected, is_on_local_fixed_drive, read_object_security, system_folder,
    };
    use crate::admin::exe_trust::{is_protected, PathRole};

    fn system32() -> PathBuf {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join("System32")
    }

    #[test]
    fn system_executable_is_protected() {
        let folder = system32();
        let exe = folder.join("cmd.exe");

        let exe_security = read_object_security(&exe).unwrap();
        let folder_security = read_object_security(&folder).unwrap();

        assert!(is_protected(PathRole::Executable, &exe_security));
        assert!(is_protected(PathRole::Folder, &folder_security));
    }

    #[test]
    fn system_executable_path_is_protected_up_to_the_root() {
        let exe = system32().join("cmd.exe");

        assert!(is_on_local_fixed_drive(&exe.to_string_lossy()));
        assert!(is_executable_protected(&exe));
    }

    #[test]
    fn system_folder_holds_cmd_and_schtasks() {
        let folder = system_folder().unwrap();

        assert!(folder.join("cmd.exe").is_file());
        assert!(folder.join("schtasks.exe").is_file());
        assert!(is_executable_protected(&folder.join("schtasks.exe")));
    }

    #[test]
    fn user_temp_file_is_not_protected() {
        let file = tempfile::NamedTempFile::new().unwrap();

        assert!(!is_executable_protected(file.path()));
    }

    #[test]
    fn missing_file_is_not_protected() {
        let dir = tempfile::tempdir().unwrap();

        assert!(!is_executable_protected(&dir.path().join("missing.exe")));
    }
}
