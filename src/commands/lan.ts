/** LAN lifecycle and saved trust. The Devices UI will translate status codes. */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import type {
  DeviceId,
  LanStatus,
  PairedDevice,
  PairingState,
  SendDevice,
  SendReport,
} from "@/types/lan";
import { call } from "./core";

export const lanStatus = () => {
  return invoke<LanStatus>(TAURI_COMMAND.LAN_STATUS);
};

export const lanSetEnabled = (enabled: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_ENABLED, { enabled });
};

/** Lets keys, tokens and sign-in links be sent and received by this device. */
export const lanSetAllowSensitive = (allow: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_ALLOW_SENSITIVE, { allow });
};

export const lanListPeers = () => {
  return invoke<PairedDevice[]>(TAURI_COMMAND.LAN_LIST_PEERS);
};

export const lanSetReceive = (deviceId: DeviceId, enabled: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_RECEIVE, { deviceId, enabled });
};

export const lanSetAutoSend = (deviceId: DeviceId, enabled: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_SET_AUTO_SEND, { deviceId, enabled });
};

export const lanRemovePeer = (deviceId: DeviceId) => {
  return invoke<void>(TAURI_COMMAND.LAN_REMOVE_PEER, { deviceId });
};

/** Sends a text card; a send that does not deliver is a report, not an error. */
export const lanSendItem = (itemId: string, device: SendDevice) => {
  return call<SendReport>(
    TAURI_COMMAND.LAN_SEND_ITEM,
    "commands:labels.sendToDevice",
    { deviceId: device.id, deviceName: device.name, itemId },
  );
};

export const lanOpenLocalNetworkSettings = () => {
  return invoke<void>(TAURI_COMMAND.LAN_OPEN_LOCAL_NETWORK_SETTINGS);
};

export const lanRestart = () => {
  return invoke<void>(TAURI_COMMAND.LAN_RESTART);
};

/** Asks Windows for administrator approval, adds the firewall rule and turns LAN on. */
export const lanAllowFirewall = () => {
  return invoke<void>(TAURI_COMMAND.LAN_ALLOW_FIREWALL);
};

/**
 * Forgets every paired device. With `removeFirewallRule` Windows first asks for administrator
 * approval, then LAN turns off too; a declined prompt changes nothing.
 */
export const lanResetTrust = (removeFirewallRule: boolean) => {
  return invoke<void>(TAURI_COMMAND.LAN_RESET_TRUST, { removeFirewallRule });
};

export const lanPairOpen = () => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_OPEN);
};

export const lanPairCancel = () => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_CANCEL);
};

export const lanPairState = () => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_STATE);
};

export const lanPairWith = (candidateId: string) => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_WITH, { candidateId });
};

export const lanPairAccept = (accept: boolean) => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_ACCEPT, { accept });
};

export const lanPairConfirm = (matches: boolean) => {
  return invoke<PairingState>(TAURI_COMMAND.LAN_PAIR_CONFIRM, { matches });
};
