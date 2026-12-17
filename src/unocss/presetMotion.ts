import type { Preset } from "unocss";
import { DROP_LANDED_MS, MOTION_EASE, MOTION_MS } from "../constants/motion";

/**
 * The CSS variables of the motion tokens (`src/constants/motion.ts`), one `:root` rule:
 * `--motion-<role>: <ms>ms`, `--motion-ease-<name>: cubic-bezier(…)` and `--motion-drop-landed`.
 */
export const motionVariablesCss = () => {
  const durations = Object.entries(MOTION_MS).map(([role, ms]) => {
    return `--motion-${role}:${ms}ms;`;
  });
  const curves = Object.entries(MOTION_EASE).map(([name, points]) => {
    return `--motion-ease-${name}:cubic-bezier(${points.join(",")});`;
  });

  const dropLanded = `--motion-drop-landed:${DROP_LANDED_MS}ms;`;

  return `:root{${[...durations, ...curves, dropLanded].join("")}}`;
};

/**
 * UnoCSS preset that prints the motion tokens as CSS variables, so SCSS reads
 * `var(--motion-press)` and classes read `duration-$motion-press` / `ease-$motion-ease-out`.
 */
export const presetMotion = (): Preset => {
  return {
    name: "plico-motion",
    preflights: [
      {
        getCSS: motionVariablesCss,
      },
    ],
  };
};
