/**
 * Whether the system asks for less motion (Windows: Settings > Accessibility > Visual effects >
 * Animation effects off). Animations are skipped or made instant when it does.
 */
export const prefersReducedMotion = () => {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
};
