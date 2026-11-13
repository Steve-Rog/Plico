import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  composeSearchKeyword,
  countLeadingPinnedItems,
  shouldRefreshCurrentGroup,
} from "./listQuery";

describe("composeSearchKeyword", () => {
  it("puts the app token in front and strips quotes", () => {
    expect(composeSearchKeyword(null, "hello")).toBe("hello");
    expect(composeSearchKeyword("Safari", "")).toBe('app:"Safari"');
    expect(composeSearchKeyword('A "b"', "x")).toBe('app:"A b" x');
  });
});

describe("shouldRefreshCurrentGroup", () => {
  it("never refreshes a pinboard or the favorites", () => {
    expect(shouldRefreshCurrentGroup("all", null, "g1", "text")).toBe(false);
    expect(shouldRefreshCurrentGroup("favorite", null, null, "text")).toBe(
      false,
    );
  });

  it("refreshes the history, and a type filter only for its kind", () => {
    expect(shouldRefreshCurrentGroup("all", null, null)).toBe(true);
    expect(shouldRefreshCurrentGroup("all", "image", null, "image")).toBe(true);
    expect(shouldRefreshCurrentGroup("all", "image", null, "text")).toBe(false);
    expect(shouldRefreshCurrentGroup("all", "image", null)).toBe(false);
  });
});

describe("countLeadingPinnedItems", () => {
  it("counts pinned items until the first unpinned or missing one", () => {
    const items = [{ isPinned: true }, { isPinned: true }, { isPinned: false }];
    const getItem = (index: number) => {
      return (items[index] as ClipboardItem | undefined) ?? null;
    };

    expect(countLeadingPinnedItems(getItem)).toBe(2);
    expect(
      countLeadingPinnedItems(() => {
        return null;
      }),
    ).toBe(0);
  });
});
