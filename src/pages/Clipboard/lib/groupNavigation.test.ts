import { describe, expect, it } from "vitest";
import { buildMoreMenuGroupKey, parseMoreMenuGroupId } from "./groupNavigation";

describe("more menu keys", () => {
  it("round-trips a pinboard id", () => {
    expect(parseMoreMenuGroupId(buildMoreMenuGroupKey("g:1"))).toBe("g:1");
    expect(parseMoreMenuGroupId("newGroup")).toBeNull();
  });
});
