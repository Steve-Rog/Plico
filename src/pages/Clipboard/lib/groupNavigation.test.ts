import { describe, expect, it } from "vitest";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import {
  buildMoreMenuGroupKey,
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

describe("more menu keys", () => {
  it("round-trips a pinboard id", () => {
    expect(parseMoreMenuGroupId(buildMoreMenuGroupKey("g:1"))).toBe("g:1");
    expect(parseMoreMenuGroupId("newGroup")).toBeNull();
  });
});
