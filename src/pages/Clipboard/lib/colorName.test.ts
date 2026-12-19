import { describe, expect, it } from "vitest";
import { hexToRgb } from "@/utils/color";
import { nearestColorName } from "./colorName";

describe("nearestColorName", () => {
  it.each([
    ["#FF9563", "coral"],
    ["#1B2A4E", "navy"],
    ["#FFFFFF", "white"],
    ["#000000", "black"],
    ["#AAA99E", "silver"],
    ["#E8DCC4", "beige"],
  ])("names %s %s", (hex, name) => {
    expect(nearestColorName(...hexToRgb(hex))).toBe(name);
  });
});
