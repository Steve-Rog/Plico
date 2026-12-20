import { describe, expect, it, vi } from "vitest";
import { cssColorToRgba, hexToRgb } from "@/utils/color";
import { describeColor, nearestColorName } from "./colorName";

vi.mock("@/utils/color", { spy: true });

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

describe("describeColor", () => {
  it("names a solid color and formats its channels", () => {
    vi.mocked(cssColorToRgba).mockReturnValueOnce([255, 149, 99, 1]);

    expect(describeColor("#FF9563")).toEqual({
      hex: "#FF9563",
      name: "coral",
      value: "#FF9563 · rgb(255 149 99)",
    });
  });

  it("includes the rounded opacity of a translucent color", () => {
    vi.mocked(cssColorToRgba).mockReturnValueOnce([32, 33, 38, 0.495]);

    expect(describeColor("rgba(32, 33, 38, 0.495)")).toEqual({
      hex: "#202126",
      name: "black",
      value: "#202126 · rgb(32 33 38) · 50 %",
    });
  });

  it("leaves gradients without a solid color description", () => {
    vi.mocked(cssColorToRgba).mockReturnValueOnce(null);

    expect(
      describeColor("linear-gradient(120deg, #1B2A4E, #FF9563)"),
    ).toBeNull();
  });
});
