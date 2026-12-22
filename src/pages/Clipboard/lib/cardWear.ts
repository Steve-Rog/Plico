import type { ClipboardItem } from "@/types/clipboard";
import type { Retention } from "@/types/settings";

const HOUR_MS = 3_600_000;
const DAY_MS = 24 * HOUR_MS;
/** Hours in each retention unit, as Rust counts them (`retention_cutoff`). */
const UNIT_HOURS: Record<Exclude<Retention["unit"], "forever">, number> = {
  days: 24,
  hours: 1,
  months: 24 * 30,
  weeks: 24 * 7,
};
/** Uses from which a card shows one more sheet under it. */
const SHEET_USES = [10, 30];
/** A card fades over the last fifth of its life, at most over its last three days. */
const FADE_SHARE = 0.2;
const MAX_FADE_MS = 3 * DAY_MS;
/** Still easy to read: the card is only on its way out. */
const MIN_OPACITY = 0.55;

type WearFields = Pick<
  ClipboardItem,
  "groupIds" | "isFavorite" | "isPinned" | "updatedAt"
>;

/**
 * How many sheets lie under a card: an often used one looks like a small pile.
 */
export function sheetCount(useCount: number) {
  return SHEET_USES.filter((uses) => {
    return useCount >= uses;
  }).length;
}

/**
 * Opacity of a card that the age rule is about to delete, 1 for every other one. Pinned and
 * favorite cards and the ones in a pinboard are never deleted, so they never fade.
 */
export function fadeOpacity(item: WearFields, retention: Retention, now: Date) {
  if (item.isPinned || item.isFavorite || item.groupIds) return 1;
  if (retention.unit === "forever" || retention.value <= 0) return 1;

  const life = retention.value * UNIT_HOURS[retention.unit] * HOUR_MS;
  const left = new Date(item.updatedAt).getTime() + life - now.getTime();
  const share = left / Math.min(life * FADE_SHARE, MAX_FADE_MS);
  if (Number.isNaN(share)) return 1;

  return MIN_OPACITY + (1 - MIN_OPACITY) * Math.min(1, Math.max(0, share));
}
