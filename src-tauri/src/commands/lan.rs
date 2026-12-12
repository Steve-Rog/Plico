//! Typed Tauri boundary for the LAN lifecycle and saved trust.

use tauri::{AppHandle, State};

use crate::core::Result;
use crate::lan::{DeviceId, LanChange, LanService, LanStatus, PairedDevice};

/// LAN IPC names come from the same macros as Tauri's invoke handler.
#[allow(
    dead_code,
    reason = "The TypeScript contract test checks this list against its IPC names"
)]
pub(crate) const LAN_COMMANDS: &[&str] = &[
    __tauri_command_name_lan_status!(),
    __tauri_command_name_lan_set_enabled!(),
    __tauri_command_name_lan_list_peers!(),
    __tauri_command_name_lan_set_receive!(),
    __tauri_command_name_lan_remove_peer!(),
    __tauri_command_name_lan_reset_trust!(),
];

#[tauri::command]
pub(crate) async fn lan_status(service: State<'_, LanService>) -> Result<LanStatus> {
    Ok(service.status().await)
}

#[tauri::command]
pub(crate) async fn lan_set_enabled(
    app: AppHandle,
    service: State<'_, LanService>,
    enabled: bool,
) -> Result<()> {
    service.change(LanChange::Enabled(enabled), app).await
}

#[tauri::command]
pub(crate) async fn lan_list_peers(service: State<'_, LanService>) -> Result<Vec<PairedDevice>> {
    service.peers().await
}

#[tauri::command]
pub(crate) async fn lan_set_receive(
    app: AppHandle,
    service: State<'_, LanService>,
    device_id: DeviceId,
    enabled: bool,
) -> Result<()> {
    service
        .change(LanChange::Receive(device_id, enabled), app)
        .await
}

#[tauri::command]
pub(crate) async fn lan_remove_peer(
    app: AppHandle,
    service: State<'_, LanService>,
    device_id: DeviceId,
) -> Result<()> {
    service.change(LanChange::Remove(device_id), app).await
}

#[tauri::command]
pub(crate) async fn lan_reset_trust(app: AppHandle, service: State<'_, LanService>) -> Result<()> {
    service.change(LanChange::Reset, app).await
}
