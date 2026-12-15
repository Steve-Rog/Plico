/** A canonical LAN fingerprint issued by Rust. */
export type DeviceId = string & { readonly __deviceId: unique symbol };

export type LanProblem =
  | "keyStoreUnavailable"
  | "peerStoreUnreadable"
  | "stateVersionUnsupported"
  | "stateUnreadable"
  | "localNetworkDenied"
  | "firewallRuleMissing"
  | "managed"
  | "inboundBlocked"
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
  recognized: boolean;
}

/** The picker label is unauthenticated until verified by comparing the codes. */
export interface PairingCandidate {
  id: string;
  name: string;
  known: boolean;
}

export type PairingFailure =
  | "mismatch"
  | "interrupted"
  | "limit"
  | "expired"
  | "cancelledRemote"
  | "rejected"
  | "protocol";

export type PairingState =
  | { state: "closed" }
  | { state: "open"; candidates: PairingCandidate[]; expiresAt: string }
  | { state: "waitingAccept"; name: string }
  | { state: "request"; name: string }
  | {
      state: "compare";
      code: string;
      peerName: string;
      attempt: number;
      maxAttempts: number;
    }
  | { state: "waitingConfirm"; peerName: string }
  | { state: "checking" }
  | {
      state: "paired";
      deviceId: DeviceId;
      name: string;
      canSend: boolean;
      canReceive: boolean | null;
    }
  | { state: "failed"; reason: PairingFailure; attemptsLeft: number };
