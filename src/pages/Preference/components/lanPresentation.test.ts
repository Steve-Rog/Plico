import { describe, expect, it } from "vitest";
import type { LanStatus } from "@/types/lan";
import {
  lanAlert,
  lanProblemFromError,
  needsPairingAgain,
} from "./lanPresentation";

const enabled: LanStatus = {
  available: true,
  deviceKind: "mac",
  deviceName: "Example Mac",
  enabled: true,
  listening: true,
};

describe("Devices presentation", () => {
  it("shows a single explicit problem ahead of the stopped listener", () => {
    expect(
      lanAlert({ ...enabled, listening: false, problem: "localNetworkDenied" }),
    ).toEqual({
      blocksSwitch: false,
      code: "localNetworkDenied",
      type: "error",
    });
  });

  it("shows retry for a saved opt-in with a stopped listener", () => {
    expect(lanAlert({ ...enabled, listening: false })?.code).toBe(
      "notListening",
    );
    expect(
      lanAlert({ ...enabled, enabled: false, listening: false }),
    ).toBeNull();
    expect(lanAlert(enabled)).toBeNull();
    expect(lanAlert(null)).toBeNull();
  });

  it("maps interim Windows and blocking D4 problems", () => {
    expect(lanAlert(null, "firewallRuleMissing")).toEqual({
      blocksSwitch: false,
      code: "firewallRuleMissing",
      type: "warning",
    });
    expect(lanAlert({ ...enabled, problem: "managed" })).toEqual({
      blocksSwitch: false,
      code: "managed",
      type: "info",
    });
    expect(lanAlert(enabled, "peerStoreUnreadable")?.blocksSwitch).toBe(true);
  });

  it("recognizes LAN refusals and leaves unrelated errors for the toast", () => {
    expect(lanProblemFromError({ code: "stateUnreadable", kind: "Lan" })).toBe(
      "stateUnreadable",
    );
    expect(
      lanProblemFromError({ code: "pairingUnavailable", kind: "Lan" }),
    ).toBeUndefined();
    expect(
      lanProblemFromError({ code: "stateUnreadable", kind: "Other" }),
    ).toBeUndefined();
  });

  it("offers repair only for one-sided trust", () => {
    expect(needsPairingAgain({ recognized: false })).toBe(true);
    expect(needsPairingAgain({ recognized: true })).toBe(false);
  });
});
