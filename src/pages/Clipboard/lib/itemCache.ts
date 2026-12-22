import type { ClipboardItem, HistoryItemLocation } from "@/types/clipboard";

/**
 * Backend page size. Slightly more than one screen; the range cache aligns requests on it.
 */
export const PAGE_SIZE = 30;
const CACHE_MAX_ROWS = 180;
const CACHE_KEEP_RADIUS = 90;

export interface ClipboardItemsRange {
  end: number;
  start: number;
}

/**
 * Whether a card shows a thumbnail Rust makes on request: an image item, or a files item whose
 * one image file is its preview.
 */
export function hasThumbnailPreview(item: ClipboardItem) {
  return item.kind === "image" || item.filesPreviewKind === "imagePreview";
}

/**
 * Cache index of the item `id`, or `null` when the cache does not hold it.
 */
export function findCachedIndex(items: Map<number, ClipboardItem>, id: string) {
  for (const [index, item] of items) {
    if (item.id === id) return index;
  }

  return null;
}

/**
 * Whether a page contradicts the cache: a changed occupant, or an item found at a different index.
 * Cards are keyed by item id, so such a page replaces the cache instead of leaving an id twice.
 */
export function cachedPositionsChanged(
  items: Map<number, ClipboardItem>,
  list: ClipboardItem[],
  start: number,
) {
  return list.some((item, offset) => {
    const index = start + offset;
    const previous = items.get(index);
    const previousIndex = findCachedIndex(items, item.id);

    return (
      (previous && previous.id !== item.id) ||
      (previousIndex !== null && previousIndex !== index)
    );
  });
}

/**
 * Insert a page at its absolute indices, keeping other cached rows unless replacing the cache. A
 * card that came back unchanged keeps its cached object, so its memoized card is not drawn again.
 */
export function mergeCachedPage(
  items: Map<number, ClipboardItem>,
  list: ClipboardItem[],
  start: number,
  total: number,
  replace = false,
) {
  const next = replace ? new Map<number, ClipboardItem>() : new Map(items);
  const cached = new Map<string, ClipboardItem>();
  for (const item of items.values()) cached.set(item.id, item);

  list.forEach((item, offset) => {
    const index = start + offset;
    if (index >= total) return;

    const previous = cached.get(item.id);
    next.set(index, previous && isSameItem(previous, item) ? previous : item);
  });

  return next;
}

/** Whether two answers of Rust hold the same card; both list the fields in the same order. */
function isSameItem(a: ClipboardItem, b: ClipboardItem) {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Seed the located page at the copy-order offset reported by Rust. */
export function seedLocationItems(location: HistoryItemLocation) {
  const { offset, page } = location;
  const items = new Map<number, ClipboardItem>();
  page.list.forEach((item, relativeIndex) => {
    items.set(offset + relativeIndex, item);
  });

  return items;
}

/** Align a requested window to backend page boundaries and clamp it to the known list. */
export function normalizeFetchRange(
  rawStartIndex: number,
  rawEndIndex: number,
  total: number,
): ClipboardItemsRange | null {
  if (rawEndIndex < 0) return null;

  const maxKnownIndex = total > 0 ? total - 1 : Math.max(0, rawEndIndex);
  const clampedStart = Math.max(0, Math.min(rawStartIndex, maxKnownIndex));
  const clampedEnd = Math.max(
    clampedStart,
    Math.min(rawEndIndex, maxKnownIndex),
  );
  const start = Math.floor(clampedStart / PAGE_SIZE) * PAGE_SIZE;
  const end = Math.ceil((clampedEnd + 1) / PAGE_SIZE) * PAGE_SIZE - 1;

  return {
    end: total > 0 ? Math.min(end, total - 1) : end,
    start,
  };
}

/** A cached window is loaded only when it has no holes. */
export function isRangeLoaded(
  items: Map<number, ClipboardItem>,
  range: ClipboardItemsRange,
) {
  for (let index = range.start; index <= range.end; index += 1) {
    if (!items.has(index)) return false;
  }

  return true;
}

/** A single in-flight request can satisfy the range if it covers both ends. */
export function hasCoveringLoadingRange(
  ranges: ClipboardItemsRange[],
  target: ClipboardItemsRange,
) {
  return ranges.some((range) => {
    return range.start <= target.start && range.end >= target.end;
  });
}

/** Evict distant rows once the cache grows beyond its budget, keeping leading pins. */
export function trimCache(
  items: Map<number, ClipboardItem>,
  viewRange: ClipboardItemsRange,
  total: number,
) {
  if (items.size <= CACHE_MAX_ROWS) return;

  const center = Math.floor((viewRange.start + viewRange.end) / 2);
  const keepStart = Math.max(0, center - CACHE_KEEP_RADIUS);
  const keepEnd = Math.min(total - 1, center + CACHE_KEEP_RADIUS);
  const leadingPinnedEnd = getLeadingPinnedEnd(items);

  for (const [index] of items) {
    if (index <= leadingPinnedEnd) continue;
    if (index < keepStart || index > keepEnd) items.delete(index);
  }
}

/** Finds the last pin in the contiguous prefix of the list. */
function getLeadingPinnedEnd(items: Map<number, ClipboardItem>) {
  let index = 0;
  let lastPinnedIndex = -1;

  while (true) {
    const item = items.get(index);
    if (!item?.isPinned) return lastPinnedIndex;

    lastPinnedIndex = index;
    index += 1;
  }
}
