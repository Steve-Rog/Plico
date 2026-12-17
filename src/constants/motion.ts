/** Durations in ms, by role. */
export const MOTION_MS = {
  enter: 180, // preview, menu, popup, arriving card
  exit: 120, // something leaves
  fade: 90, // opacity only
  move: 160, // ring, tab pill
  press: 120, // button or card pressed
  shift: 220, // cards making room
} as const;

/** Cubic Bézier control points. Fades are always `linear`. */
export const MOTION_EASE = {
  out: [0.23, 1, 0.32, 1],
  pop: [0.2, 0.9, 0.3, 1.2], // rare confirmations only
} as const;

/**
 * The drop confirmation on a pinboard tab (`.drop-landed`): longer than any role, since it
 * overshoots and settles. The page also reads it as `--motion-drop-landed`.
 */
export const DROP_LANDED_MS = 450;

export type MotionRole = keyof typeof MOTION_MS;
export type MotionEaseName = keyof typeof MOTION_EASE;
