import { describe, expect, it } from "vitest";
import { RECEIVED_GLOW_WINDOW_MS, shouldGlow } from "./receivedGlow";

const NOW = Date.parse("2026-12-19T10:00:00.000Z");

/** A received card copied `ageMs` before `NOW`. */
const received = (ageMs: number, id = "a") => {
  return {
    createdAt: new Date(NOW - ageMs).toISOString(),
    id,
    sourceDeviceId: "device-1",
  };
};

describe("shouldGlow", () => {
  it("glows a card received just now", () => {
    expect(shouldGlow(received(0), NOW, new Set())).toBe(true);
  });

  it("glows a card received within the window", () => {
    expect(
      shouldGlow(received(RECEIVED_GLOW_WINDOW_MS - 1), NOW, new Set()),
    ).toBe(true);
  });

  it("does not glow once the window has passed", () => {
    expect(shouldGlow(received(RECEIVED_GLOW_WINDOW_MS), NOW, new Set())).toBe(
      false,
    );
  });

  it("does not glow a card copied on this device", () => {
    const local = { ...received(0), sourceDeviceId: null };

    expect(shouldGlow(local, NOW, new Set())).toBe(false);
  });

  it("does not glow a card twice", () => {
    expect(shouldGlow(received(0), NOW, new Set(["a"]))).toBe(false);
  });

  it("does not glow a copy time that does not parse or lies ahead", () => {
    const broken = { ...received(0), createdAt: "not a date" };

    expect(shouldGlow(broken, NOW, new Set())).toBe(false);
    expect(shouldGlow(received(-1000), NOW, new Set())).toBe(false);
  });
});
