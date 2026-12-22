import { describe, expect, it } from "vitest";
import { createDust, DUST_DRIFT_MS, dustTime, wrap } from "./dust";

describe("createDust", () => {
  it("is always the same, inside the card", () => {
    const dust = createDust();

    expect(createDust()).toEqual(dust);
    expect(
      dust.every(({ x, y }) => {
        return x >= 0 && x < 1 && y >= 0 && y < 1;
      }),
    ).toBe(true);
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

describe("wrap", () => {
  it("comes back in from the other side", () => {
    expect(wrap(-2, 10)).toBe(8);
    expect(wrap(12, 10)).toBe(2);
    expect(wrap(4, 10)).toBe(4);
  });
});
