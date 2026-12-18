import type { LanProblem, LanStatus } from "@/types/lan";

/** A status problem, or the one refusal that only a command reports. */
export type LanRefusal = LanProblem | "firewallDeclined";

/** The edits a Devices section runs, one at a time. */
export type LanEdit =
  | "autoSend"
  | "enable"
  | "firewall"
  | "restart"
  | "receive"
  | "sensitive"
  | "remove"
  | "reset";

const problems = {
  elevatedUnsupported: { blocksSwitch: true, type: "error" },
  firewallDeclined: { blocksSwitch: false, type: "warning" },
  firewallRuleMissing: { blocksSwitch: false, type: "warning" },
  inboundBlocked: { blocksSwitch: false, type: "warning" },
  keyStoreUnavailable: { blocksSwitch: true, type: "error" },
  localNetworkDenied: { blocksSwitch: false, type: "error" },
  managed: { blocksSwitch: false, type: "info" },
  peerStoreUnreadable: { blocksSwitch: true, type: "error" },
  stateUnreadable: { blocksSwitch: true, type: "error" },
  stateVersionUnsupported: { blocksSwitch: true, type: "error" },
} as const satisfies Record<
  LanRefusal,
  { type: "error" | "warning" | "info"; blocksSwitch: boolean }
>;

/**
 * Gives an explicit LAN problem priority over a stopped listener. A missing firewall rule counts
 * only with LAN on: otherwise turning it on explains the rule first.
 */
export function lanAlert(status: LanStatus | null, refused?: LanRefusal) {
  const problem = refused ?? status?.problem;

  if (problem === "firewallRuleMissing" && !status?.enabled) return null;

  if (problem) return { code: problem, ...problems[problem] };

  if (status?.enabled && !status.listening) {
    return {
      blocksSwitch: false,
      code: "notListening",
      type: "warning",
    } as const;
  }

  return null;
}

/** Recognizes the structured errors that this view can display as network alerts. */
export function lanProblemFromError(error: unknown): LanRefusal | undefined {
  if (
    error &&
    typeof error === "object" &&
    "kind" in error &&
    error.kind === "Lan" &&
    "code" in error &&
    typeof error.code === "string" &&
    Object.keys(problems).includes(error.code)
  ) {
    return error.code as LanRefusal;
  }

  return void 0;
}

/** Where a refused edit shows: the firewall explanation, the network alert or a toast. */
export function refusalView(action: LanEdit, problem?: LanRefusal) {
  if (!problem) return "toast";
  if (action === "enable" && problem === "firewallRuleMissing") {
    return "firewallDialog";
  }
  // Nothing changed and the reset dialog stays open; the alert would say that sharing is off.
  if (action === "reset" && problem === "firewallDeclined") return "toast";

  return "alert";
}

/** Shows repair when the trusted peer no longer recognizes this installation. */
export function needsPairingAgain(peer: { recognized: boolean }) {
  return !peer.recognized;
}
