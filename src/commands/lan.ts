/** LAN lifecycle and saved trust. The Devices UI will translate status codes. */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import type { DeviceId, LanStatus, PairedDevice } from "@/types/lan";

export const lanStatus = () => {
  return invoke<LanStatus>(TAURI_COMMAND.LAN_STATUS);
};

export const lanSetEnabled = (enabled: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_ENABLED, { enabled });
};

export const lanListPeers = () => {
  return invoke<PairedDevice[]>(TAURI_COMMAND.LAN_LIST_PEERS);
};

export const lanSetReceive = (deviceId: DeviceId, enabled: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_RECEIVE, { deviceId, enabled });
};

export const lanRemovePeer = (deviceId: DeviceId) => {
  return invoke<void>(TAURI_COMMAND.LAN_REMOVE_PEER, { deviceId });
};

export const lanResetTrust = () => {
  return invoke<void>(TAURI_COMMAND.LAN_RESET_TRUST);
};
