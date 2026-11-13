import { describe, expect, it } from "vitest";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import {
  buildMoreMenuGroupKey,
  getAdjacentCategory,
  parseMoreMenuGroupId,
  selectAdjacentCustomGroup,
} from "./groupNavigation";

const groups = [
  { id: "a" },
  { id: "b" },
  { id: "c" },
] as ClipboardGroupRecord[];

describe("selectAdjacentCustomGroup", () => {
  it("cycles forward and backward", () => {
    expect(selectAdjacentCustomGroup(groups, "c", false)).toBe("a");
    expect(selectAdjacentCustomGroup(groups, "a", true)).toBe("c");
    expect(selectAdjacentCustomGroup(groups, "a", false)).toBe("b");
  });

  it("starts at the end the direction points to", () => {
    expect(selectAdjacentCustomGroup(groups, null, false)).toBe("a");
    expect(selectAdjacentCustomGroup(groups, null, true)).toBe("c");
    expect(selectAdjacentCustomGroup([], null, false)).toBeNull();
  });
});

describe("getAdjacentCategory", () => {
  const options = ["text", "image", "files"];

  it("cycles and wraps", () => {
    expect(getAdjacentCategory(options, "text", 1)).toBe("image");
    expect(getAdjacentCategory(options, "files", 1)).toBe("text");
    expect(getAdjacentCategory(options, "text", -1)).toBe("files");
  });

  it("starts at the end the arrow points to", () => {
    expect(getAdjacentCategory(options, null, 1)).toBe("text");
    expect(getAdjacentCategory(options, null, -1)).toBe("files");
  });
});

describe("more menu keys", () => {
  it("round-trips a pinboard id", () => {
    expect(parseMoreMenuGroupId(buildMoreMenuGroupKey("g:1"))).toBe("g:1");
    expect(parseMoreMenuGroupId("newGroup")).toBeNull();
  });
});
