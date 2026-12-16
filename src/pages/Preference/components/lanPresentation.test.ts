import { describe, expect, it } from "vitest";
import type { LanStatus } from "@/types/lan";
import {
  lanAlert,
  lanProblemFromError,
  needsPairingAgain,
  refusalView,
} from "./lanPresentation";

const enabled: LanStatus = {
  allowSensitive: false,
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

  it("maps Windows hints and blocking D4 problems", () => {
    expect(lanAlert({ ...enabled, problem: "firewallRuleMissing" })).toEqual({
      blocksSwitch: false,
      code: "firewallRuleMissing",
      type: "warning",
    });
    expect(lanAlert({ ...enabled, problem: "inboundBlocked" })?.type).toBe(
      "warning",
    );
    expect(lanAlert({ ...enabled, problem: "managed" })).toEqual({
      blocksSwitch: false,
      code: "managed",
      type: "info",
    });
    expect(lanAlert(enabled, "peerStoreUnreadable")?.blocksSwitch).toBe(true);
  });

  it("ignores a missing firewall rule while LAN is off", () => {
    const off: LanStatus = { ...enabled, enabled: false, listening: false };

    expect(lanAlert({ ...off, problem: "firewallRuleMissing" })).toBeNull();
    expect(
      lanAlert({ ...off, problem: "firewallRuleMissing" }, "firewallDeclined")
        ?.code,
    ).toBe("firewallDeclined");
  });

  it("explains the rule on enable and keeps a declined reset in its dialog", () => {
    expect(refusalView("enable", "firewallRuleMissing")).toBe("firewallDialog");
    expect(refusalView("restart", "firewallRuleMissing")).toBe("alert");
    expect(refusalView("firewall", "firewallDeclined")).toBe("alert");
    expect(refusalView("reset", "firewallDeclined")).toBe("toast");
    expect(refusalView("reset", "stateUnreadable")).toBe("alert");
    expect(refusalView("firewall")).toBe("toast");
  });

  it("recognizes LAN refusals and leaves unrelated errors for the toast", () => {
    expect(lanProblemFromError({ code: "stateUnreadable", kind: "Lan" })).toBe(
      "stateUnreadable",
    );
    expect(lanProblemFromError({ code: "firewallDeclined", kind: "Lan" })).toBe(
      "firewallDeclined",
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
