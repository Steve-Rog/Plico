/** A canonical LAN fingerprint issued by Rust. */
export type DeviceId = string & { readonly __deviceId: unique symbol };

export type LanProblem =
  | "keyStoreUnavailable"
  | "peerStoreUnreadable"
  | "stateVersionUnsupported"
  | "stateUnreadable"
  | "localNetworkDenied"
  | "firewallRuleMissing"
  | "elevatedUnsupported";

export type SendResult =
  | "delivered"
  | "offline"
  | "receiveOff"
  | "refused"
  | "busy"
  | "sensitive"
  | "tooLarge"
  | "incompatible"
  | "unconfirmed"
  | "notPaired"
  | "failed"
  | "cancelled";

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
