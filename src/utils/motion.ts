import {
  MOTION_EASE,
  MOTION_MS,
  type MotionEaseName,
  type MotionRole,
} from "@/constants/motion";

/** A named curve of `MOTION_EASE`, or `linear` for fades. */
export type MotionEasing = MotionEaseName | "linear";

/**
 * Whether the system asks for less motion (Windows: Settings > Accessibility > Visual effects >
 * Animation effects off). Animations are skipped or made instant when it does. Read at the moment
 * an animation starts; components that must re-render on a change use `usePrefersReducedMotion`.
 */
export const prefersReducedMotion = () => {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
};

/** The axis a slot of a list moves on: cards on the shelf go across, Paste Stack rows down. */
export type SlotAxis = "x" | "y";

/** A slot moving further than this many places jumps instead of sliding. */
export const MAX_SHIFT_PLACES = 8;

/**
 * Offset an element is drawn at right now on `axis` by its `transform`, running animations
 * included, in px.
 */
export const readTranslate = (element: Element, axis: SlotAxis) => {
  const { transform } = getComputedStyle(element);
  if (transform === "none") return 0;

  const matrix = new DOMMatrixReadOnly(transform);

  return axis === "x" ? matrix.m41 : matrix.m42;
};

/**
 * Px a slot that moved from index `from` to index `to` starts away from its new place, `step` px
 * apart, so it can slide there: positive when it moved back (left or up). Null when it did not
 * move or moved too far to slide.
 */
export const resolveShift = (from: number, to: number, step: number) => {
  const places = from - to;
  if (places === 0 || Math.abs(places) > MAX_SHIFT_PLACES) return null;

  return places * step;
};

/**
 * CSS `translate` function moving `px` on `axis`.
 */
export const translateOn = (axis: SlotAxis, px: number) => {
  return axis === "x" ? `translateX(${px}px)` : `translateY(${px}px)`;
};

/**
 * CSS `cubic-bezier(…)` of a named curve; `linear` stays `linear`.
 */
export const cssEasing = (ease: MotionEasing) => {
  if (ease === "linear") return "linear";

  return `cubic-bezier(${MOTION_EASE[ease].join(", ")})`;
};

/**
 * Timing for the Web Animations API (`element.animate(keyframes, timing)`), in ms.
 */
export const animationTiming = (role: MotionRole, ease: MotionEasing) => {
  return { duration: MOTION_MS[role], easing: cssEasing(ease) };
};

/**
 * A Motion `transition`, in seconds. The curve is a fresh array: Motion may keep a reference.
 */
export const motionTransition = (role: MotionRole, ease: MotionEasing) => {
  return {
    duration: MOTION_MS[role] / 1000,
    ease:
      ease === "linear"
        ? ("linear" as const)
        : ([...MOTION_EASE[ease]] as [number, number, number, number]),
  };
};

/** A Motion `transition` that jumps: reduced motion where Motion's own setting does not apply. */
export const INSTANT = { duration: 0 } as const;

/**
 * When the search is cleared after a close: once the macOS panel has slid away and ordered out
 * (`CLIPBOARD_PANEL_HIDE_DELAY`, 200 ms), so the cards do not change while they leave.
 */
export const SHELF_CLEAR_AFTER_HIDE_MS = 240;
