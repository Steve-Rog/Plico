import { describe, expect, it } from "vitest";
import { buildConnectorPath, clamp, resolveConnector } from "./geometry";

describe("preview connector geometry", () => {
  it.each([
    [450, 0, "right", "left", { x: 100, y: 30 }, { x: 450, y: 30 }],
    [-250, 0, "left", "right", { x: 0, y: 30 }, { x: -150, y: 30 }],
    [0, -180, "top", "bottom", { x: 50, y: 0 }, { x: 50, y: -120 }],
    [0, 68, "bottom", "top", { x: 50, y: 60 }, { x: 50, y: 68 }],
  ])(
    "chooses facing edges for a target at (%i, %i)",
    (left, top, sourceSide, targetSide, source, target) => {
      const sourceRect = { height: 60, left: 0, top: 0, width: 100 };
      const targetRect = { ...sourceRect, left, top };

      expect(resolveConnector(sourceRect, targetRect)).toMatchObject({
        source,
        sourceDot: source,
        sourceSide,
        target,
        targetDot: target,
        targetSide,
      });
    },
  );

  it("limits the control point distance for a long horizontal connector", () => {
    const source = { height: 60, left: -900, top: -200, width: 100 };
    const target = { ...source, left: -450 };

    expect(resolveConnector(source, target)).toMatchObject({
      control1: { x: -736, y: -170 },
      control2: { x: -514, y: -170 },
      path: "M -800 -170 C -736 -170 -514 -170 -450 -170",
    });
  });

  it("formats one cubic curve with coordinates rounded to two decimals", () => {
    expect(
      buildConnectorPath(
        { x: -1.234, y: 2 },
        { x: -0.5, y: 3.456 },
        { x: 4.5, y: 5.678 },
        { x: 6, y: 7.809 },
      ),
    ).toBe("M -1.23 2 C -0.5 3.46 4.5 5.68 6 7.81");
  });

  it.each([
    [-2, 0],
    [5, 5],
    [12, 10],
  ])("clamps %i to %i", (value, expected) => {
    expect(clamp(value, 0, 10)).toBe(expected);
  });
});
