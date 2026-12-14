/** A canonical LAN fingerprint issued by Rust. */
export type DeviceId = string & { readonly __deviceId: unique symbol };

export type LanProblem =
  | "keyStoreUnavailable"
  | "peerStoreUnreadable"
  | "stateVersionUnsupported"
  | "stateUnreadable"
  | "firewallRuleMissing"
  | "elevatedUnsupported";

export interface LanStatus {
  enabled: boolean;
  available: boolean;
  deviceName: string;
  deviceKind: "mac" | "pc";
  listening: boolean;
  problem?: LanProblem;
}

export interface PairedDevice {
  deviceId: DeviceId;
  name: string;
  pairedAt: string;
  receiveEnabled: boolean;
  online: boolean;
}
