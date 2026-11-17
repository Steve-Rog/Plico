import { describe, expect, it } from "vitest";
import { hasPointerMoved } from "./pointer";

describe("hasPointerMoved", () => {
  it("is false right after the shelf shows, before any position is known", () => {
    expect(hasPointerMoved(null, { x: 992, y: 955 })).toBe(false);
  });

  it("is false when the content moved under a still cursor", () => {
    expect(hasPointerMoved({ x: 992, y: 955 }, { x: 992, y: 955 })).toBe(false);
  });

  it("is true when the mouse moves on either axis", () => {
    expect(hasPointerMoved({ x: 992, y: 955 }, { x: 990, y: 955 })).toBe(true);
    expect(hasPointerMoved({ x: 992, y: 955 }, { x: 992, y: 954 })).toBe(true);
  });
});
