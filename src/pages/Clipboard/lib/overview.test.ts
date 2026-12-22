import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  columnOf,
  moveInOverview,
  overviewColumns,
  pinchTarget,
} from "./overview";

// Five cards today, two yesterday.
const items = ["a", "b", "c", "d", "e", "f", "g"].map((id) => {
  return { id } as ClipboardItem;
});
const columns = overviewColumns(items, (item) => {
  return "fg".includes(item.id)
    ? { key: "yesterday", label: "Yesterday" }
    : { key: "now", label: "Now" };
});

describe("overviewColumns", () => {
  it("stacks three cards and starts a column at each group", () => {
    expect(
      columns.map((column) => {
        return [column.label, column.start, column.items.length];
      }),
    ).toEqual([
      ["Now", 0, 3],
      [null, 3, 2],
      ["Yesterday", 5, 2],
    ]);
  });

  it("has no labels without time groups", () => {
    const plain = overviewColumns(items, () => {
      return null;
    });

    expect(plain).toHaveLength(3);
    expect(plain[0].label).toBeNull();
  });
});

describe("moveInOverview", () => {
  it.each([
    [0, "up", 0],
    [2, "down", 3],
    [6, "down", 6],
    [2, "right", 4],
    [4, "right", 6],
    [6, "left", 4],
    [1, "left", 1],
    [1, "pageDown", 6],
    [6, "pageUp", 1],
    [3, "first", 0],
    [0, "last", 6],
  ] as const)("from %i %s to %i", (from, move, to) => {
    expect(moveInOverview(columns, from, move)).toBe(to);
  });

  it("stays at 0 without cards", () => {
    expect(moveInOverview([], 4, "right")).toBe(0);
  });
});

describe("columnOf", () => {
  it("finds the column of a card", () => {
    expect(
      [0, 2, 3, 6].map((index) => {
        return columnOf(columns, index);
      }),
    ).toEqual([0, 0, 1, 2]);
  });
});

describe("pinchTarget", () => {
  it("needs a clear pinch", () => {
    expect([1, 0.9, 0.8, 1.2, 1.3].map(pinchTarget)).toEqual([
      null,
      null,
      "overview",
      null,
      "cards",
    ]);
  });
});
