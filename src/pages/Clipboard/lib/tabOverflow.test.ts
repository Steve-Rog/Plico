import { describe, expect, it } from "vitest";
import { countFittingTabs, getViewPillKey } from "./tabOverflow";

describe("countFittingTabs", () => {
  it("keeps every tab when they all fit with the button slot", () => {
    // 80 + 6 + 90 + 36 = 212
    expect(countFittingTabs([80, 90], 212, 6, 36)).toBe(2);
  });

  it("always reserves the button slot", () => {
    expect(countFittingTabs([80, 90], 211, 6, 36)).toBe(1);
    expect(countFittingTabs([80], 115, 6, 36)).toBe(0);
  });

  it("stops at the first tab that does not fit, in order", () => {
    expect(countFittingTabs([50, 200, 20], 280, 6, 36)).toBe(1);
  });

  it("counts no gap before the first tab", () => {
    expect(countFittingTabs([80], 116, 6, 36)).toBe(1);
  });

  it("fits nothing in no space or with no tabs", () => {
    expect(countFittingTabs([80, 90], 0, 6, 36)).toBe(0);
    expect(countFittingTabs([], 500, 6, 36)).toBe(0);
  });

  it("does not cut real tab widths as the old 28 px estimate did", () => {
    const widths = Array.from({ length: 15 }, () => {
      return 85;
    });
    const count = countFittingTabs(widths, 600, 6, 36);

    expect(count).toBe(6);
    expect(count * 85 + (count - 1) * 6 + 36).toBeLessThanOrEqual(600);
  });
});

describe("getViewPillKey", () => {
  it("names the range tabs", () => {
    expect(getViewPillKey({ kind: "range", range: "all" }, [], [])).toBe(
      "range:all",
    );
    expect(getViewPillKey({ kind: "range", range: "favorite" }, [], [])).toBe(
      "range:favorite",
    );
  });

  it("names an inline pinboard, or more when it overflows", () => {
    const view = { groupId: "b", kind: "pinboard" } as const;

    expect(getViewPillKey(view, ["a", "b"], ["c"])).toBe("pinboard:b");
    expect(getViewPillKey(view, ["a"], ["b", "c"])).toBe("more");
  });

  it("has no tab for a pinboard that is not shown", () => {
    expect(getViewPillKey({ groupId: "x", kind: "pinboard" }, ["a"], [])).toBe(
      null,
    );
  });
});
