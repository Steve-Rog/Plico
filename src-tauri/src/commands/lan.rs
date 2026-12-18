//! Typed Tauri boundary for the LAN lifecycle and saved trust.

use tauri::{AppHandle, State, WebviewWindow};

use super::admin::window_handle;
use crate::core::Result;
use crate::lan::{
    DeviceId, DeviceName, LanChange, LanService, LanStatus, PairedDevice, PairingState, SendReport,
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

/// Lets recognized keys, tokens and credential links be sent and received by this device.
#[tauri::command]
pub(crate) async fn lan_set_allow_sensitive(
    app: AppHandle,
    service: State<'_, LanService>,
    allow: bool,
) -> Result<()> {
    service.change(LanChange::AllowSensitive(allow), app).await
}

#[tauri::command]
pub(crate) async fn lan_list_peers(service: State<'_, LanService>) -> Result<Vec<PairedDevice>> {
    Ok(service.peers().await)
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
pub(crate) async fn lan_set_auto_send(
    app: AppHandle,
    service: State<'_, LanService>,
    device_id: DeviceId,
    enabled: bool,
) -> Result<()> {
    service
        .change(LanChange::AutoSend(device_id, enabled), app)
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
pub(crate) async fn lan_reset_trust(
    app: AppHandle,
    service: State<'_, LanService>,
    window: WebviewWindow,
    remove_firewall_rule: bool,
) -> Result<()> {
    if remove_firewall_rule {
        return service
            .reset_with_firewall(window_handle(&window), app)
            .await;
    }
    service
        .change(LanChange::Reset { turn_off: false }, app)
        .await
}

/// Adds the Windows Firewall rule, with the administrator prompt over the calling window, and
/// turns LAN on.
#[tauri::command]
pub(crate) async fn lan_allow_firewall(
    app: AppHandle,
    service: State<'_, LanService>,
    window: WebviewWindow,
) -> Result<()> {
    service.allow_firewall(window_handle(&window), app).await
}

/// Sends a text card to a paired device. `device_name` is only repeated in the outcome text,
/// when the device is no longer paired.
#[tauri::command]
pub(crate) async fn lan_send_item(
    app: AppHandle,
    service: State<'_, LanService>,
    item_id: String,
    device_id: DeviceId,
    device_name: DeviceName,
) -> Result<SendReport> {
    Ok(crate::lan::send_item(&app, &service, &item_id, &device_id, &device_name).await)
}

#[cfg(target_os = "macos")]
const LOCAL_NETWORK_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

/// Opens the fixed macOS privacy pane for Local Network permission.
#[cfg(target_os = "macos")]
#[tauri::command]
pub(crate) async fn lan_open_local_network_settings(app: AppHandle) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    if let Err(error) = app
        .opener()
        .open_url(LOCAL_NETWORK_SETTINGS_URL, None::<&str>)
    {
        log::warn!("Could not open Local Network settings: {error}");
        return Err(crate::core::AppError::user(
            crate::i18n::commands::Key::LanOpenNetworkSettingsFailed,
        ));
    }
    Ok(())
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
    Ok(service.pair_state())
}

#[tauri::command]
pub(crate) async fn lan_pair_with(
    service: State<'_, LanService>,
    candidate_id: String,
) -> Result<PairingState> {
    Ok(service.pair_with(&candidate_id))
}

#[tauri::command]
pub(crate) async fn lan_pair_accept(
    service: State<'_, LanService>,
    accept: bool,
) -> Result<PairingState> {
    Ok(service.pair_accept(accept))
}

#[tauri::command]
pub(crate) async fn lan_pair_confirm(
    service: State<'_, LanService>,
    matches: bool,
) -> Result<PairingState> {
    Ok(service.pair_confirm(matches))
}

#[cfg(test)]
mod tests {
    #[test]
    fn pairing_commands_match_typescript() {
        let constants = include_str!("../../../src/constants/commands.ts");
        macro_rules! check_commands {
            ($($command:ident),+ $(,)?) => {
                $(
                    let _ = super::$command;
                    assert!(constants.contains(concat!("\"", stringify!($command), "\"")));
                )+
            };
        }
        #[cfg(target_os = "macos")]
        check_commands!(lan_open_local_network_settings);
        check_commands!(
            lan_pair_open,
            lan_pair_cancel,
            lan_pair_state,
            lan_pair_with,
            lan_pair_accept,
            lan_pair_confirm,
        );
    }
}
