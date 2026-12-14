//! Typed Tauri boundary for the LAN lifecycle and saved trust.

use tauri::{AppHandle, State};

use crate::core::Result;
use crate::lan::{
    DeviceId, LanChange, LanService, LanStatus, PairedDevice, PairingState, SendResult,
};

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

#[tauri::command]
pub(crate) async fn lan_pair_open(
    service: State<'_, LanService>,
    app: AppHandle,
) -> Result<PairingState> {
    service.pair_open(app).await
}

#[tauri::command]
pub(crate) async fn lan_pair_cancel(service: State<'_, LanService>) -> Result<PairingState> {
    Ok(service.pair_cancel().await)
}

#[tauri::command]
pub(crate) async fn lan_pair_state(service: State<'_, LanService>) -> Result<PairingState> {
    Ok(service.pair_state().await)
}

#[tauri::command]
pub(crate) async fn lan_pair_with(
    service: State<'_, LanService>,
    candidate_id: String,
) -> Result<PairingState> {
    Ok(service.pair_with(&candidate_id).await)
}

#[tauri::command]
pub(crate) async fn lan_pair_accept(
    service: State<'_, LanService>,
    accept: bool,
) -> Result<PairingState> {
    Ok(service.pair_accept(accept).await)
}

#[tauri::command]
pub(crate) async fn lan_pair_confirm(
    service: State<'_, LanService>,
    matches: bool,
) -> Result<PairingState> {
    Ok(service.pair_confirm(matches).await)
}

#[cfg(test)]
mod tests {
    const LAN_PAIR_OPEN: &str = stringify!(lan_pair_open);
    const LAN_PAIR_CANCEL: &str = stringify!(lan_pair_cancel);
    const LAN_PAIR_STATE: &str = stringify!(lan_pair_state);
    const LAN_PAIR_WITH: &str = stringify!(lan_pair_with);
    const LAN_PAIR_ACCEPT: &str = stringify!(lan_pair_accept);
    const LAN_PAIR_CONFIRM: &str = stringify!(lan_pair_confirm);

    #[test]
    fn pairing_command_names_match_typescript() {
        let constants = include_str!("../../../src/constants/commands.ts");
        for name in [
            LAN_PAIR_OPEN,
            LAN_PAIR_CANCEL,
            LAN_PAIR_STATE,
            LAN_PAIR_WITH,
            LAN_PAIR_ACCEPT,
            LAN_PAIR_CONFIRM,
        ] {
            assert!(constants.contains(&format!("\"{name}\"")));
        }
    }
}
