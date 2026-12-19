import { describe, expect, it } from "vitest";
import { PLICO_COLORS } from "@/constants/brand";
import { hexToRgb, swatchTextColor } from "./color";

const WHITE = hexToRgb(PLICO_COLORS.white);
const GRAPHITE = hexToRgb(PLICO_COLORS.graphite);

describe("swatchTextColor", () => {
  it.each([
    ["a light swatch", [255, 149, 99, 1], WHITE, PLICO_COLORS.ink],
    ["a dark swatch", [27, 42, 78, 1], WHITE, PLICO_COLORS.white],
    ["white", [255, 255, 255, 1], GRAPHITE, PLICO_COLORS.ink],
    [
      "a translucent dark swatch on white",
      [32, 33, 38, 0.5],
      WHITE,
      PLICO_COLORS.ink,
    ],
    [
      "a translucent dark swatch on graphite",
      [32, 33, 38, 0.5],
      GRAPHITE,
      PLICO_COLORS.white,
    ],
  ] as const)(
    "picks the readable text on %s",
    (_, rgba, backdrop, expected) => {
      expect(swatchTextColor([...rgba], backdrop)).toBe(expected);
    },
  );
});
