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
  | "refusedSensitive"
  | "busy"
  | "sensitive"
  | "protected"
  | "tooLarge"
  | "incompatible"
  | "unconfirmed"
  | "notPaired"
  | "failed"
  | "cancelled";

/** Localized by Rust, which shows the same text as a system notification. */
export interface SendOutcomeText {
  title: string;
  body: string;
}

export interface SendReport {
  result: SendResult;
  /** Null once delivered. */
  problem: SendOutcomeText | null;
  /** False when the shelf closed meanwhile: Rust already told the user what matters. */
  toast: boolean;
}

/** A recipient picked in the card menu, named as the menu showed it. */
export interface SendDevice {
  id: DeviceId;
  name: string;
}

export interface LanStatus {
  enabled: boolean;
  allowSensitive: boolean;
  available: boolean;
  deviceName: string;
  deviceKind: "mac" | "pc";
  listening: boolean;
  problem?: LanProblem;
}

export interface PairedDevice {
  autoSend: boolean;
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
