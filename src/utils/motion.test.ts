import { describe, expect, it } from "vitest";
import { DROP_LANDED_MS, MOTION_EASE, MOTION_MS } from "@/constants/motion";
import { motionVariablesCss } from "@/unocss/presetMotion";
import {
  animationTiming,
  cssEasing,
  INSTANT,
  motionTransition,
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
