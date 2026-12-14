//! Typed Tauri boundary for the LAN lifecycle and saved trust.

use tauri::{AppHandle, State};

use crate::core::Result;
use crate::lan::{DeviceId, LanChange, LanService, LanStatus, PairedDevice, SendResult};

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

#[tauri::command]
pub(crate) async fn lan_send_item(
    service: State<'_, LanService>,
    item_id: String,
    device_id: DeviceId,
) -> Result<SendResult> {
    Ok(service.send(&item_id, &device_id).await)
}

#[tauri::command]
pub(crate) async fn lan_restart(app: AppHandle, service: State<'_, LanService>) -> Result<()> {
    service.change(LanChange::Restart, app).await
}
