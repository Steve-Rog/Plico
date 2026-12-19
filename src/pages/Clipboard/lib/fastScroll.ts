import { CARD_INSET, CARD_STEP } from "./cardLayout";

/** Scroll speed above which the time pill shows, px/s: six cards a second. */
export const FAST_SCROLL_SPEED = 1800;
/** The speed is the distance scrolled over this many ms. */
export const FAST_SCROLL_WINDOW_MS = 100;
/** The pill hides this many ms after the last fast scroll or long jump. */
export const FAST_SCROLL_HOLD_MS = 500;
/** A Home / End / PgUp / PgDn jump over more cards than this shows the pill. */
export const FAST_SCROLL_JUMP_CARDS = 3;

export interface ScrollSample {
  left: number;
  time: number;
}

/**
 * Adds a `scrollLeft` reading, keeping the last window plus the reading just before it. A reading
 * after a pause longer than the window starts a new run: an instant jump is its own baseline, so
 * it never counts as a fast scroll.
 */
export function recordScroll(
  samples: readonly ScrollSample[],
  sample: ScrollSample,
): ScrollSample[] {
  const last = samples[samples.length - 1];
  const gap = last ? sample.time - last.time : 0;
  if (!last || gap < 0 || gap > FAST_SCROLL_WINDOW_MS) return [sample];

  const since = sample.time - FAST_SCROLL_WINDOW_MS;
  const kept = [...samples, sample];
  while (kept.length > 2 && kept[1].time <= since) kept.shift();

  return kept;
}

/**
 * Px/s over the last window: the distance from where the list was at the window's start
 * (between two readings) to the newest reading. A run younger than the window counts from its
 * first reading over the whole window, so a scroll that has just started does not spike.
 */
export function scrollSpeed(samples: readonly ScrollSample[]) {
  const first = samples[0];
  const newest = samples[samples.length - 1];
  if (!first || !newest) return 0;

  const since = newest.time - FAST_SCROLL_WINDOW_MS;
  let from = first.left;
  const next = samples[1];
  if (first.time < since && next) {
    const part = (since - first.time) / (next.time - first.time);
    from = first.left + (next.left - first.left) * part;
  }

  return (Math.abs(newest.left - from) * 1000) / FAST_SCROLL_WINDOW_MS;
}

export function isFastScroll(samples: readonly ScrollSample[]) {
  return scrollSpeed(samples) > FAST_SCROLL_SPEED;
}

export function isLongJump(from: number, to: number) {
  return Math.abs(to - from) > FAST_SCROLL_JUMP_CARDS;
}

/**
 * Index of the card slot under the middle of the viewport: the card the pill names.
 */
export function centerIndex(scrollLeft: number, viewportWidth: number) {
  const middle = Math.max(0, scrollLeft) + viewportWidth / 2;

  return Math.max(0, Math.floor((middle - CARD_INSET) / CARD_STEP));
}
