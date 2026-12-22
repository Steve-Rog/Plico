import { describe, expect, it } from "vitest";
import { fadeOpacity, sheetCount } from "./cardWear";

const now = new Date("2026-12-22T12:00:00Z");
const month = { unit: "months", value: 1 } as const;
const usedDaysAgo = (days: number, fields = {}) => {
  return {
    isFavorite: false,
    isPinned: false,
    updatedAt: new Date(now.getTime() - days * 86_400_000).toISOString(),
    ...fields,
  };
};

describe("sheetCount", () => {
  it("grows with the uses", () => {
    expect([1, 9, 10, 29, 30, 500].map(sheetCount)).toEqual([0, 0, 1, 1, 2, 2]);
  });
});

describe("fadeOpacity", () => {
  it("fades over the last three days of a month", () => {
    expect(fadeOpacity(usedDaysAgo(26), month, now)).toBe(1);
    expect(fadeOpacity(usedDaysAgo(28.5), month, now)).toBeCloseTo(0.775);
    expect(fadeOpacity(usedDaysAgo(40), month, now)).toBe(0.55);
  });

  it("never fades what is kept", () => {
    for (const kept of [
      { isPinned: true },
      { isFavorite: true },
      { groupIds: "a" },
    ]) {
      expect(fadeOpacity(usedDaysAgo(40, kept), month, now)).toBe(1);
    }
    const forever = { unit: "forever", value: 1 } as const;
    expect(fadeOpacity(usedDaysAgo(4000), forever, now)).toBe(1);
  });
});
