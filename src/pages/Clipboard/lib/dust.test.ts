import { describe, expect, it } from "vitest";
import {
  createDust,
  DUST_DRIFT_MS,
  dustTime,
  placeGrain,
  scatterAt,
} from "./dust";

const DUST = createDust();

describe("createDust", () => {
  it("is always the same, inside the card", () => {
    expect(createDust()).toEqual(DUST);
    expect(
      DUST.every(({ x, y }) => {
        return x >= 0 && x <= 1 && y >= 0 && y <= 1;
      }),
    ).toBe(true);
  });

  it("leaves no trace of the card's sides", () => {
    const nearSide = DUST.filter(({ x, y }) => {
      return Math.min(x, 1 - x, y, 1 - y) < 0.05;
    });

    expect(nearSide.length).toBeLessThan(DUST.length * 0.05);
    for (const grain of nearSide) expect(grain.alpha).toBeLessThan(0.15);
  });
});

describe("placeGrain", () => {
  it("floats around its place, then blows away and vanishes", () => {
    const grain = DUST[0];
    const resting = placeGrain(grain, 30, 0, 284, 200);
    const gone = placeGrain(grain, 30, 1, 284, 200);

    expect(Math.abs(resting.x - grain.x * 284)).toBeLessThanOrEqual(16);
    expect(Math.abs(resting.y - grain.y * 200)).toBeLessThanOrEqual(16);
    expect(resting.alpha).toBeGreaterThan(0);
    expect(gone.alpha).toBe(0);
  });
});

describe("dustTime", () => {
  it("runs, slows down without a jump and stops", () => {
    expect(dustTime(0)).toBe(0);
    expect(dustTime(5_000)).toBe(5);
    expect(dustTime(10_001)).toBeCloseTo(10, 2);
    expect(dustTime(DUST_DRIFT_MS)).toBe(11);
    expect(dustTime(DUST_DRIFT_MS + 60_000)).toBe(11);
  });
});

describe("scatterAt", () => {
  it("goes from one end to the other", () => {
    expect(scatterAt(0, 240, 0, 1)).toBe(0);
    expect(scatterAt(120, 240, 0, 1)).toBeCloseTo(0.875);
    expect(scatterAt(240, 240, 0, 1)).toBe(1);
  });

  it("stays a number when there is nothing to move or the frame came early", () => {
    expect(scatterAt(0, 0, 0, 0)).toBe(0);
    expect(scatterAt(-3, 240, 0, 1)).toBe(0);
  });
});
