import type { LanStatus, PairedDevice, PairingState } from "@/types/lan";

const NONE_FOUND_DELAY_MS = 15_000;

export interface PairingSession {
  snapshot: PairingState;
  deadline: number | null;
  emptySince: number | null;
  peerName: string | null;
}

/** Keeps the deadline and remote name from earlier snapshots of this dialog. */
export function updatePairingSession(
  previous: PairingSession | null,
  snapshot: PairingState,
  now: number,
): PairingSession {
  if (snapshot.state === "open") {
    const deadline = Date.parse(snapshot.expiresAt);
    const emptySince =
      previous?.deadline === deadline ? (previous.emptySince ?? now) : now;

    return {
      deadline,
      emptySince: snapshot.candidates.length === 0 ? emptySince : null,
      peerName: null,
      snapshot,
    };
  }

  return {
    deadline: previous?.deadline ?? null,
    emptySince: null,
    peerName:
      "peerName" in snapshot
        ? snapshot.peerName
        : "name" in snapshot
          ? snapshot.name
          : (previous?.peerName ?? null),
    snapshot,
  };
}

/** Retryable failures retain their Rust pairing window and still need cancellation. */
export function needsPairingCancel(snapshot: PairingState) {
  switch (snapshot.state) {
    case "closed":
    case "paired":
      return false;
    case "failed":
      return snapshot.attemptsLeft > 0;
    default:
      return true;
  }
}

/** Maps exceptional snapshots to their dialog copy and action. */
export function pairingView(snapshot: PairingState, peers: PairedDevice[]) {
  if (snapshot.state === "paired") {
    if (snapshot.canReceive === false) return "selfCannotReceive";
    if (snapshot.canSend) return "done";

    const peer = peers.find((saved) => {
      return saved.deviceId === snapshot.deviceId;
    });
    if (peer?.recognized === false) return "oneSided";

    return "peerCannotReceive";
  }

  if (snapshot.state === "failed") {
    return snapshot.reason === "protocol" ? "interrupted" : snapshot.reason;
  }

  return snapshot.state;
}

/** Selects the outcome copy for this platform and the peer information we have. */
export function pairingOutcomeCopy(
  snapshot: Extract<PairingState, { state: "paired" | "failed" }>,
  peers: PairedDevice[],
  deviceKind: LanStatus["deviceKind"],
  peerName: string | null,
) {
  const view = pairingView(snapshot, peers);
  const key = `lanDevices.pair.${view}`;

  if (snapshot.state === "failed") {
    return {
      bodyKey:
        view === "cancelledRemote" && !peerName
          ? `${key}.unknown`
          : `${key}.body`,
      titleKey:
        view === "rejected" && !peerName ? `${key}.unknown` : `${key}.title`,
      view,
    };
  }

  return {
    bodyKey:
      view === "peerCannotReceive" && snapshot.canReceive === null
        ? `${key}.unconfirmed`
        : `${key}.body`,
    titleKey:
      view === "selfCannotReceive" || view === "oneSided"
        ? `${key}.title.${deviceKind}`
        : `${key}.title`,
    view,
  };
}

/** Formats the remaining time without changing the state owned by Rust. */
export function pairingCountdown(deadline: number, now: number) {
  const seconds = Math.max(0, Math.ceil((deadline - now) / 1000));
  const minutesLabel = String(Math.floor(seconds / 60)).padStart(2, "0");
  const secondsLabel = String(seconds % 60).padStart(2, "0");

  return `${minutesLabel}:${secondsLabel}`;
}

/** The empty picker keeps listening after its discovery hint appears. */
export function pairingSearchStatus(
  emptySince: number | null,
  now: number,
  hasNetworkProblem: boolean,
) {
  if (emptySince === null) return null;
  if (hasNetworkProblem) return "networkProblem";

  return now - emptySince >= NONE_FOUND_DELAY_MS ? "noneFound" : "searching";
}
