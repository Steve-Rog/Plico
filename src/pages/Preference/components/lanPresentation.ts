import type { LanProblem, LanStatus } from "@/types/lan";

const problems = {
  elevatedUnsupported: { blocksSwitch: true, type: "error" },
  firewallRuleMissing: { blocksSwitch: false, type: "warning" },
  keyStoreUnavailable: { blocksSwitch: true, type: "error" },
  localNetworkDenied: { blocksSwitch: false, type: "error" },
  managed: { blocksSwitch: false, type: "info" },
  peerStoreUnreadable: { blocksSwitch: true, type: "error" },
  stateUnreadable: { blocksSwitch: true, type: "error" },
  stateVersionUnsupported: { blocksSwitch: true, type: "error" },
} as const satisfies Record<
  LanProblem,
  { type: "error" | "warning" | "info"; blocksSwitch: boolean }
>;

/** Gives an explicit LAN problem priority over a stopped listener. */
export function lanAlert(status: LanStatus | null, refused?: LanProblem) {
  const problem = refused ?? status?.problem;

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
export function lanProblemFromError(error: unknown): LanProblem | undefined {
  if (
    error &&
    typeof error === "object" &&
    "kind" in error &&
    error.kind === "Lan" &&
    "code" in error &&
    typeof error.code === "string" &&
    Object.keys(problems).includes(error.code)
  ) {
    return error.code as LanProblem;
  }

  return void 0;
}

/** Shows repair when the trusted peer no longer recognizes this installation. */
export function needsPairingAgain(peer: { recognized: boolean }) {
  return !peer.recognized;
}
