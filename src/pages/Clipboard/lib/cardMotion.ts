import { CARD_STEP } from "./cardLayout";

/** A card moving further than this many places jumps instead of sliding. */
export const MAX_SHIFT_PLACES = 8;
/** Scale a card shrinks to while it leaves, and grows from when it arrives. */
export const CARD_AWAY_SCALE = "0.96";

/**
 * Px a card that moved from index `from` to index `to` starts away from its new place, so it can
 * slide there: positive when it moved left. Null when it did not move or moved too far to slide.
 */
export const resolveShift = (from: number, to: number) => {
  const places = from - to;
  if (places === 0 || Math.abs(places) > MAX_SHIFT_PLACES) return null;

  return places * CARD_STEP;
};

/**
 * Ids that arrive among known cards: in `after` but not in `before`, at an index where `before`
 * held another id. Cards at indices `before` did not know (a page loaded by scrolling) are not
 * arrivals. Both maps go from index to item id.
 */
export const findArrivals = (
  before: ReadonlyMap<number, string>,
  after: ReadonlyMap<number, string>,
) => {
  const known = new Set(before.values());
  const arrivals = new Set<string>();

  for (const [index, id] of after) {
    if (known.has(id) || !before.has(index)) continue;

    arrivals.add(id);
  }

  return arrivals;
};

/**
 * Index → id map of the cached `items`, only at indices from `start` to `end` when a range is
 * given: the input of `findArrivals`.
 */
export const mapIds = (
  items: ReadonlyMap<number, { id: string }>,
  range?: { end: number; start: number },
) => {
  const ids = new Map<number, string>();
  for (const [index, item] of items) {
    if (range && (index < range.start || index > range.end)) continue;

    ids.set(index, item.id);
  }

  return ids;
};
