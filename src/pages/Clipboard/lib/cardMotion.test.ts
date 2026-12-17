import { describe, expect, it } from "vitest";
import { findArrivals } from "./cardMotion";

/** Index → id map of `ids`, starting at `start`. */
const idsAt = (start: number, ids: string[]) => {
  return new Map(
    ids.map((id, offset) => {
      return [start + offset, id] as const;
    }),
  );
};

describe("findArrivals", () => {
  it("finds a new copy at the start", () => {
    const before = idsAt(0, ["a", "b", "c"]);
    const after = idsAt(0, ["new", "a", "b", "c"]);

    expect(findArrivals(before, after)).toEqual(new Set(["new"]));
  });

  it("finds a card restored among its old neighbours", () => {
    const before = idsAt(0, ["a", "c", "d"]);
    const after = idsAt(0, ["a", "b", "c", "d"]);

    expect(findArrivals(before, after)).toEqual(new Set(["b"]));
  });

  it("does not count cards that only moved", () => {
    const before = idsAt(0, ["a", "b", "c"]);
    const after = idsAt(0, ["c", "a", "b"]);

    expect(findArrivals(before, after).size).toBe(0);
  });

  it("does not count a page loaded at indices nobody knew", () => {
    const before = idsAt(0, ["a", "b", "c"]);
    const after = idsAt(0, ["a", "b", "c", "d", "e"]);

    expect(findArrivals(before, after).size).toBe(0);
  });

  it("counts a card pinned from out of view", () => {
    // The view knew indices 0–2 only; the pinned card was further on.
    const before = idsAt(0, ["a", "b", "c"]);
    const after = idsAt(0, ["pinned", "a", "b", "c", "d"]);

    expect(findArrivals(before, after)).toEqual(new Set(["pinned"]));
  });
});
