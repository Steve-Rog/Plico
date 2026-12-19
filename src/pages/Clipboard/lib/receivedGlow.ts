import type { ClipboardItem } from "@/types/clipboard";

/** A card received from another device glows only within this long of its copy time, in ms. */
export const RECEIVED_GLOW_WINDOW_MS = 30_000;

/** Length of the whole glow, in ms. */
export const RECEIVED_GLOW_MS = 1600;

/** How long the glow holds full strength before it fades out, in ms. */
export const RECEIVED_GLOW_HOLD_MS = 400;

/** The glow's opacity over time: held at full, then faded out (play it `linear`). */
export const RECEIVED_GLOW_KEYFRAMES: Keyframe[] = [
  { opacity: 1 },
  { offset: RECEIVED_GLOW_HOLD_MS / RECEIVED_GLOW_MS, opacity: 1 },
  { opacity: 0 },
];

/**
 * Whether a card should glow now: it came from another device, its copy time (`createdAt`, the one
 * the preview shows) is less than `RECEIVED_GLOW_WINDOW_MS` before `now`, and it has not glowed in
 * this run. A copy time that does not parse never glows.
 */
export const shouldGlow = (
  item: Pick<ClipboardItem, "createdAt" | "id" | "sourceDeviceId">,
  now: number,
  glowed: ReadonlySet<string>,
) => {
  if (!item.sourceDeviceId || glowed.has(item.id)) return false;

  const age = now - Date.parse(item.createdAt);

  return age >= 0 && age < RECEIVED_GLOW_WINDOW_MS;
};
