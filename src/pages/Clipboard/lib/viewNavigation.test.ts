import { describe, expect, it } from "vitest";
import type { ShelfView } from "@/stores/clipboardView";
import {
  getAdjacentView,
  getRangeShortcutTarget,
  isSameView,
  listShelfViews,
} from "./viewNavigation";

const history: ShelfView = { kind: "range", range: "all" };
const favorites: ShelfView = { kind: "range", range: "favorite" };
const work: ShelfView = { groupId: "work", kind: "pinboard" };
const home: ShelfView = { groupId: "home", kind: "pinboard" };

const views = listShelfViews([{ id: "work" }, { id: "home" }]);

describe("listShelfViews", () => {
  it("puts History and Favorites before the pinboards, in bar order", () => {
    expect(views).toEqual([history, favorites, work, home]);
    expect(listShelfViews([])).toEqual([history, favorites]);
  });
});

describe("isSameView", () => {
  it("compares the kind and its value", () => {
    expect(isSameView(work, { groupId: "work", kind: "pinboard" })).toBe(true);
    expect(isSameView(work, home)).toBe(false);
    expect(isSameView(history, favorites)).toBe(false);
    expect(isSameView(history, work)).toBe(false);
    expect(isSameView(work, history)).toBe(false);
  });
});

describe("getAdjacentView", () => {
  it("steps forward through History, Favorites and the pinboards, then around", () => {
    expect(getAdjacentView(views, history, 1)).toEqual(favorites);
    expect(getAdjacentView(views, favorites, 1)).toEqual(work);
    expect(getAdjacentView(views, work, 1)).toEqual(home);
    expect(getAdjacentView(views, home, 1)).toEqual(history);
  });

  it("steps backward, around the start", () => {
    expect(getAdjacentView(views, history, -1)).toEqual(home);
    expect(getAdjacentView(views, work, -1)).toEqual(favorites);
  });

  it("switches between History and Favorites without pinboards", () => {
    const ranges = listShelfViews([]);

    expect(getAdjacentView(ranges, history, 1)).toEqual(favorites);
    expect(getAdjacentView(ranges, favorites, 1)).toEqual(history);
    expect(getAdjacentView(ranges, history, -1)).toEqual(favorites);
  });

  it("skips a hidden pinboard: from it, forward takes the first, backward the last", () => {
    const hidden: ShelfView = { groupId: "hidden", kind: "pinboard" };

    expect(getAdjacentView(views, hidden, 1)).toEqual(history);
    expect(getAdjacentView(views, hidden, -1)).toEqual(home);
  });

  it("has nothing to step to in an empty list", () => {
    expect(getAdjacentView([], history, 1)).toBeNull();
  });
});

describe("getRangeShortcutTarget", () => {
  it("leads from Favorites to History and from anywhere else to Favorites", () => {
    expect(getRangeShortcutTarget(favorites)).toBe("all");
    expect(getRangeShortcutTarget(history)).toBe("favorite");
    expect(getRangeShortcutTarget(work)).toBe("favorite");
  });
});
