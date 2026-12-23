import { describe, expect, it } from "vitest";
import type { DeviceId, PairedDevice } from "@/types/lan";
import { autoSendChanges } from "./autoSend";

const device = (id: string, autoSend: boolean): PairedDevice => {
  return {
    autoSend,
    deviceId: id as DeviceId,
    name: id,
    online: true,
    pairedAt: "2026-01-01T10:00:00Z",
    receiveEnabled: true,
    recognized: true,
  };
};

describe("autoSendChanges", () => {
  it("flips only the chosen device while sharing is on", () => {
    const peers = [device("mac", true), device("pc", false)];

    expect(autoSendChanges(peers, true, peers[1])).toEqual([
      { autoSend: true, deviceId: "pc" },
    ]);
    expect(autoSendChanges(peers, true, peers[0])).toEqual([
      { autoSend: false, deviceId: "mac" },
    ]);
  });

  it("does not wake other saved choices when sharing was off", () => {
    const peers = [device("mac", true), device("pc", false)];

    expect(autoSendChanges(peers, false, peers[1])).toEqual([
      { autoSend: false, deviceId: "mac" },
      { autoSend: true, deviceId: "pc" },
    ]);
  });

  it("keeps a choice already saved for the chosen device", () => {
    const peers = [device("mac", true)];

    expect(autoSendChanges(peers, false, peers[0])).toEqual([]);
  });
});
