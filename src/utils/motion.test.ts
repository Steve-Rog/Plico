import { describe, expect, it } from "vitest";
import { DROP_LANDED_MS, MOTION_EASE, MOTION_MS } from "@/constants/motion";
import { motionVariablesCss } from "@/unocss/presetMotion";
import {
  animationTiming,
  cssEasing,
  INSTANT,
  MAX_SHIFT_PLACES,
  motionTransition,
  resolveShift,
  translateOn,
} from "./motion";

describe("motion tokens", () => {
  it("prints every token as a CSS variable", () => {
    const css = motionVariablesCss();

    for (const [role, ms] of Object.entries(MOTION_MS)) {
      expect(css).toContain(`--motion-${role}:${ms}ms;`);
    }
    for (const [name, points] of Object.entries(MOTION_EASE)) {
      expect(css).toContain(
        `--motion-ease-${name}:cubic-bezier(${points.join(",")});`,
      );
    }
    expect(css).toContain(`--motion-drop-landed:${DROP_LANDED_MS}ms;`);
  });

  it("gives Web Animations timing in ms", () => {
    expect(animationTiming("enter", "out")).toEqual({
      duration: 180,
      easing: "cubic-bezier(0.23, 1, 0.32, 1)",
    });
    expect(cssEasing("linear")).toBe("linear");
  });

  it("gives Motion transitions in seconds", () => {
    expect(motionTransition("press", "pop")).toEqual({
      duration: 0.12,
      ease: [0.2, 0.9, 0.3, 1.2],
    });
    expect(motionTransition("fade", "linear")).toEqual({
      duration: 0.09,
      ease: "linear",
    });
    expect(INSTANT.duration).toBe(0);
  });
});

describe("resolveShift", () => {
  it.each([
    ["a card", 300],
    ["a Paste Stack row", 58],
  ])("starts %s that moved back one place a step after it", (_label, step) => {
    expect(resolveShift(3, 2, step)).toBe(step);
  });

  it("starts a slot that moved on one place a step before it", () => {
    expect(resolveShift(0, 1, 300)).toBe(-300);
  });

  it("does not shift a slot that stayed", () => {
    expect(resolveShift(4, 4, 300)).toBeNull();
  });

  it("slides up to the limit of places, then jumps", () => {
    expect(resolveShift(MAX_SHIFT_PLACES, 0, 58)).toBe(MAX_SHIFT_PLACES * 58);
    expect(resolveShift(MAX_SHIFT_PLACES + 1, 0, 58)).toBeNull();
    expect(resolveShift(0, MAX_SHIFT_PLACES + 1, 58)).toBeNull();
  });

  it("moves on the slot's axis", () => {
    expect(translateOn("x", 300)).toBe("translateX(300px)");
    expect(translateOn("y", -58)).toBe("translateY(-58px)");
  });
});
