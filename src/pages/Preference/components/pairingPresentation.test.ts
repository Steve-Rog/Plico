import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  DeviceId,
  LanStatus,
  PairedDevice,
  PairingState,
} from "@/types/lan";
import {
  needsPairingCancel,
  pairingCountdown,
  pairingOutcomeCopy,
  pairingSearchStatus,
  pairingView,
  updatePairingSession,
} from "./pairingPresentation";

const peer: PairedDevice = {
  autoSend: false,
  deviceId: "synthetic-peer" as DeviceId,
  name: "Test Mac",
  online: true,
  pairedAt: "2026-01-01T00:00:00Z",
  receiveEnabled: true,
  recognized: true,
};

const open = {
  candidates: [],
  expiresAt: "2026-01-01T00:02:00Z",
  state: "open",
} satisfies PairingState;

const failed = {
  attemptsLeft: 2,
  reason: "mismatch",
  state: "failed",
} satisfies PairingState;

const paired = {
  canReceive: true,
  canSend: true,
  deviceId: peer.deviceId,
  name: peer.name,
  state: "paired",
} satisfies PairingState;

describe("pairing dialog views", () => {
  it.each<{ state: PairingState; view: string }>([
    { state: { state: "closed" }, view: "closed" },
    { state: open, view: "open" },
    {
      state: { name: peer.name, state: "waitingAccept" },
      view: "waitingAccept",
    },
    { state: { name: peer.name, state: "request" }, view: "request" },
    {
      state: {
        attempt: 2,
        code: "482913",
        maxAttempts: 3,
        peerName: peer.name,
        state: "compare",
      },
      view: "compare",
    },
    {
      state: { peerName: peer.name, state: "waitingConfirm" },
      view: "waitingConfirm",
    },
    { state: { state: "checking" }, view: "checking" },
    { state: paired, view: "done" },
    { state: { ...paired, canReceive: null }, view: "done" },
    { state: { ...paired, canReceive: false }, view: "selfCannotReceive" },
    {
      state: { ...paired, canReceive: false, canSend: false },
      view: "selfCannotReceive",
    },
    { state: { ...paired, canSend: false }, view: "peerCannotReceive" },
    {
      state: { ...paired, canReceive: null, canSend: false },
      view: "peerCannotReceive",
    },
    { state: failed, view: "mismatch" },
    { state: { ...failed, reason: "interrupted" }, view: "interrupted" },
    { state: { ...failed, reason: "protocol" }, view: "interrupted" },
    { state: { ...failed, attemptsLeft: 0, reason: "limit" }, view: "limit" },
    {
      state: { ...failed, attemptsLeft: 0, reason: "expired" },
      view: "expired",
    },
    {
      state: { ...failed, reason: "cancelledRemote" },
      view: "cancelledRemote",
    },
    { state: { ...failed, reason: "rejected" }, view: "rejected" },
  ])("maps $state.state to $view", ({ state, view }) => {
    expect(pairingView(state, [peer])).toBe(view);
  });

  it("uses the recognition flag of the paired device alone", () => {
    const outcome: PairingState = {
      ...paired,
      canReceive: null,
      canSend: false,
    };
    expect(
      pairingView(outcome, [
        { ...peer, deviceId: "other-peer" as DeviceId, recognized: false },
        peer,
      ]),
    ).toBe("peerCannotReceive");
    expect(pairingView(outcome, [{ ...peer, recognized: false }])).toBe(
      "oneSided",
    );
  });

  it("keeps the active window deadline and the last remote name for failure copy", () => {
    const picker = updatePairingSession(null, open, 0);
    const request = updatePairingSession(
      picker,
      { name: peer.name, state: "waitingAccept" },
      1000,
    );
    const rejected = updatePairingSession(
      request,
      { ...failed, reason: "rejected" },
      2000,
    );

    expect(rejected.deadline).toBe(Date.parse(open.expiresAt));
    expect(rejected.peerName).toBe(peer.name);
    expect(updatePairingSession(rejected, open, 3000).peerName).toBeNull();
  });

  it("revokes admission for active and retryable snapshots only", () => {
    expect(needsPairingCancel(open)).toBe(true);
    expect(needsPairingCancel({ state: "checking" })).toBe(true);
    expect(needsPairingCancel(failed)).toBe(true);
    expect(
      needsPairingCancel({ ...failed, attemptsLeft: 0, reason: "limit" }),
    ).toBe(false);
    expect(
      needsPairingCancel({ ...failed, attemptsLeft: 0, reason: "expired" }),
    ).toBe(false);
    expect(needsPairingCancel(paired)).toBe(false);
    expect(needsPairingCancel({ state: "closed" })).toBe(false);
  });
});

describe("pairing outcome copy", () => {
  it.each<{
    body: string;
    kind?: LanStatus["deviceKind"];
    peers?: PairedDevice[];
    remoteName?: string;
    snapshot: Parameters<typeof pairingOutcomeCopy>[0];
    title: string;
  }>([
    {
      body: "done.body",
      snapshot: paired,
      title: "done.title",
    },
    {
      body: "selfCannotReceive.body",
      kind: "pc",
      snapshot: { ...paired, canReceive: false },
      title: "selfCannotReceive.title.pc",
    },
    {
      body: "oneSided.body",
      peers: [{ ...peer, recognized: false }],
      snapshot: { ...paired, canSend: false },
      title: "oneSided.title.mac",
    },
    {
      body: "peerCannotReceive.body",
      snapshot: { ...paired, canSend: false },
      title: "peerCannotReceive.title",
    },
    {
      body: "peerCannotReceive.unconfirmed",
      snapshot: { ...paired, canReceive: null, canSend: false },
      title: "peerCannotReceive.title",
    },
    {
      body: "mismatch.body",
      snapshot: failed,
      title: "mismatch.title",
    },
    {
      body: "interrupted.body",
      snapshot: { ...failed, reason: "protocol" },
      title: "interrupted.title",
    },
    {
      body: "cancelledRemote.body",
      remoteName: peer.name,
      snapshot: { ...failed, reason: "cancelledRemote" },
      title: "cancelledRemote.title",
    },
    {
      body: "cancelledRemote.unknown",
      snapshot: { ...failed, reason: "cancelledRemote" },
      title: "cancelledRemote.title",
    },
    {
      body: "rejected.body",
      remoteName: peer.name,
      snapshot: { ...failed, reason: "rejected" },
      title: "rejected.title",
    },
    {
      body: "rejected.body",
      snapshot: { ...failed, reason: "rejected" },
      title: "rejected.unknown",
    },
  ])("selects $title and $body", (example) => {
    const { body, kind, peers, remoteName, snapshot, title } = example;
    expect(
      pairingOutcomeCopy(
        snapshot,
        peers ?? [peer],
        kind ?? "mac",
        remoteName ?? null,
      ),
    ).toMatchObject({
      bodyKey: `lanDevices.pair.${body}`,
      titleKey: `lanDevices.pair.${title}`,
    });
  });
});

describe("pairing clock", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the empty-picker hint after fifteen seconds with no candidates", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
    const picker = updatePairingSession(null, open, Date.now());
    vi.advanceTimersByTime(14_999);
    expect(pairingSearchStatus(picker.emptySince, Date.now(), false)).toBe(
      "searching",
    );
    vi.advanceTimersByTime(1);
    expect(pairingSearchStatus(picker.emptySince, Date.now(), false)).toBe(
      "noneFound",
    );
    expect(pairingSearchStatus(picker.emptySince, Date.now(), true)).toBe(
      "networkProblem",
    );

    const found = updatePairingSession(
      picker,
      {
        ...open,
        candidates: [{ id: "synthetic", known: false, name: peer.name }],
      },
      Date.now(),
    );
    expect(pairingSearchStatus(found.emptySince, Date.now(), false)).toBeNull();
    const emptyAgain = updatePairingSession(found, open, Date.now());
    expect(pairingSearchStatus(emptyAgain.emptySince, Date.now(), false)).toBe(
      "searching",
    );
  });

  it.each([
    [120_000, "02:00"],
    [59_500, "01:00"],
    [9_000, "00:09"],
    [1, "00:01"],
    [0, "00:00"],
    [-1, "00:00"],
  ])("formats %d milliseconds as %s", (remaining, formatted) => {
    expect(pairingCountdown(remaining, 0)).toBe(formatted);
  });
});
