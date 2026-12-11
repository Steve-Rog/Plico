//! Administrator launch support (Windows only; other platforms report "not elevated" and refuse).
//!
//! The persistent setting records intent. The current process token remains the
//! source of truth for whether the app is actually elevated.

#[cfg(any(target_os = "windows", test))]
mod exe_trust;
#[cfg(any(target_os = "windows", test))]
mod task_xml;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub(crate) use windows::process_elevation;
#[cfg(target_os = "windows")]
pub use windows::{
    handle_startup_auto_elevation, has_stale_scheduled_tasks, is_running_as_admin,
    launch_elevated_current_process, remove_legacy_scheduled_task, remove_stale_scheduled_tasks,
    status, sync_scheduled_task,
};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLaunchStatus {
    pub configured: bool,
    pub running_as_admin: bool,
    pub task_ready: bool,
    /// Whether only administrators can change the executable, so the no-prompt launch tasks may
    /// exist. False for a per-user install: every elevated launch then asks through UAC.
    pub executable_protected: bool,
    /// Tasks of "Run as administrator" exist that this process (not elevated) cannot delete and
    /// should not keep: the setting is off, or the executable is not protected. Preferences
    /// offers one elevated delete ([`remove_stale_scheduled_tasks`]).
    pub stale_tasks: bool,
}

#[cfg(not(target_os = "windows"))]
pub fn status(configured: bool) -> AdminLaunchStatus {
    AdminLaunchStatus {
        configured,
        running_as_admin: false,
        task_ready: false,
        executable_protected: false,
        stale_tasks: false,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_running_as_admin() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn has_stale_scheduled_tasks(configured: bool) -> bool {
    let _ = configured;
    false
}

#[cfg(not(target_os = "windows"))]
pub fn remove_stale_scheduled_tasks(
    configured: bool,
    owner: Option<isize>,
) -> crate::core::Result<()> {
    let _ = (configured, owner);
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn sync_scheduled_task(configured: bool) {
    let _ = configured;
}

#[cfg(not(target_os = "windows"))]
pub fn launch_elevated_current_process() -> crate::core::Result<()> {
    Err(crate::core::AppError::Other(anyhow::anyhow!(
        "administrator launch is only available on Windows"
    )))
}

#[cfg(not(target_os = "windows"))]
pub fn handle_startup_auto_elevation() {}
