import { useCallback, useEffect, useRef, useState } from "react";
import { ensureImageThumbnail, listClipboardItems } from "@/commands";
import type {
  ClipboardItem,
  ClipboardItemQuery,
  HistoryItemLocation,
} from "@/types/clipboard";

/**
 * Backend page size. Slightly more than one screen; the range cache aligns requests on it.
 */
const PAGE_SIZE = 30;
const PRELOAD_ROWS = 30;
const CACHE_MAX_ROWS = 180;
const CACHE_KEEP_RADIUS = 90;

interface ClipboardItemsRange {
  end: number;
  start: number;
}

interface FetchRangeOptions {
  force?: boolean;
  replace?: boolean;
  token: number;
}

/**
 * Clipboard list range cache: Rust stays the only truth for querying, sorting, searching and
 * cutting payloads;
 * the frontend only caches the few loaded rows around Virtuoso's visible range, so infinite
 * scrolling never holds the whole list.
 */
export const useClipboardItems = (
  query: ClipboardItemQuery,
  location: HistoryItemLocation | null = null,
) => {
  const queryRef = useRef(query);

  const requestTokenRef = useRef(0);
  const itemsRef = useRef(new Map<number, ClipboardItem>());
  const totalRef = useRef(0);
  const loadingRangesRef = useRef<ClipboardItemsRange[]>([]);
  const loadedInitialRef = useRef(false);
  const viewRangeRef = useRef<ClipboardItemsRange>({
    end: PAGE_SIZE - 1,
    start: 0,
  });
  const thumbnailRequestsRef = useRef(new Set<string>());
  const thumbnailQueueRef = useRef<string[]>([]);
  const thumbnailWorkingRef = useRef(false);
  const recoverViewportRef = useRef(false);

  const [items, setItems] = useState(() => {
    return new Map<number, ClipboardItem>();
  });
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [loadedInitial, setLoadedInitial] = useState(false);
  const [loadingRangeCount, setLoadingRangeCount] = useState(0);
  const [seededLocationId, setSeededLocationId] = useState<string | null>(null);

  const commitItems = useCallback((nextItems: Map<number, ClipboardItem>) => {
    itemsRef.current = nextItems;
    setItems(nextItems);
  }, []);

  const commitTotal = useCallback((nextTotal: number) => {
    totalRef.current = nextTotal;
    setTotal(nextTotal);
  }, []);

  const commitLoadedInitial = useCallback((nextLoadedInitial: boolean) => {
    loadedInitialRef.current = nextLoadedInitial;
    setLoadedInitial(nextLoadedInitial);
  }, []);

  const resetLoadingRanges = useCallback(() => {
    loadingRangesRef.current = [];
    setLoadingRangeCount(0);
  }, []);

  const addLoadingRange = useCallback((range: ClipboardItemsRange) => {
    loadingRangesRef.current = [...loadingRangesRef.current, range];
    setLoadingRangeCount(loadingRangesRef.current.length);
  }, []);

  const removeLoadingRange = useCallback((range: ClipboardItemsRange) => {
    loadingRangesRef.current = loadingRangesRef.current.filter((current) => {
      return current.start !== range.start || current.end !== range.end;
    });
    setLoadingRangeCount(loadingRangesRef.current.length);
  }, []);

  /**
   * Makes the thumbnail of one queued card and patches the cached item; a card the cache dropped
   * meanwhile is skipped and asked again by its next fetch.
   */
  const fillThumbnail = useCallback(
    async (id: string) => {
      if (findCachedIndex(itemsRef.current, id) === null) {
        thumbnailRequestsRef.current.delete(id);
        return;
      }

      const path = await ensureImageThumbnail(id);
      if (!path) return;

      thumbnailRequestsRef.current.delete(id);
      const index = findCachedIndex(itemsRef.current, id);
      if (index === null) return;

      const current = itemsRef.current.get(index);
      if (!current) return;

      const nextItems = new Map(itemsRef.current);
      nextItems.set(index, { ...current, imageThumbnailPath: path });
      commitItems(nextItems);
    },
    [commitItems],
  );

  /**
   * Fills in the thumbnails of image (and one-image files) cards listed without one, so a card
   * never loads the original: one request at a time across all pages (each scales a full image
   * in Rust), the newest listed first. Ids stay in the Set while queued and after a failure, so a
   * card is not asked twice; a success drops it, so a slower fetch that wiped the patch asks
   * again.
   */
  const drainThumbnailQueue = useCallback(async () => {
    if (thumbnailWorkingRef.current) return;

    thumbnailWorkingRef.current = true;
    try {
      let id = thumbnailQueueRef.current.shift();
      while (id !== void 0) {
        await fillThumbnail(id);
        id = thumbnailQueueRef.current.shift();
      }
    } finally {
      thumbnailWorkingRef.current = false;
    }
  }, [fillThumbnail]);

  const requestMissingThumbnails = useCallback(
    (list: ClipboardItem[]) => {
      const missing = list.filter((item) => {
        return (
          hasThumbnailPreview(item) &&
          !item.imageThumbnailPath &&
          !thumbnailRequestsRef.current.has(item.id)
        );
      });
      if (missing.length === 0) return;

      for (const item of missing) {
        thumbnailRequestsRef.current.add(item.id);
      }
      thumbnailQueueRef.current = [
        ...missing.map((item) => {
          return item.id;
        }),
        ...thumbnailQueueRef.current,
      ];
      void drainThumbnailQueue();
    },
    [drainThumbnailQueue],
  );

  const fetchRange = useCallback(
    async (
      rawStartIndex: number,
      rawEndIndex: number,
      options: FetchRangeOptions,
    ) => {
      const range = normalizeFetchRange(
        rawStartIndex,
        rawEndIndex,
        totalRef.current,
      );
      if (range === null) return;

      const currentItems = itemsRef.current;
      if (!options.force) {
        if (isRangeLoaded(currentItems, range)) return;
        if (hasCoveringLoadingRange(loadingRangesRef.current, range)) return;
      }

      addLoadingRange(range);

      try {
        const page = await listClipboardItems({
          ...queryRef.current,
          limit: range.end - range.start + 1,
          offset: range.start,
        });

        if (options.token !== requestTokenRef.current) return;

        const nextTotal = Math.max(0, page.total);
        const shifted =
          queryRef.current.copyOrder &&
          !options.replace &&
          (nextTotal !== totalRef.current ||
            page.list.some((item, offset) => {
              const index = range.start + offset;
              const previous = itemsRef.current.get(index);
              const previousIndex = findCachedIndex(itemsRef.current, item.id);

              return (
                (previous && previous.id !== item.id) ||
                (previousIndex !== null && previousIndex !== index)
              );
            }));
        const nextItems =
          options.replace || shifted
            ? new Map<number, ClipboardItem>()
            : new Map(itemsRef.current);

        if (shifted) {
          requestTokenRef.current += 1;
          resetLoadingRanges();
          recoverViewportRef.current = true;
          setLoading(false);
        }

        page.list.forEach((item, offset) => {
          const index = range.start + offset;
          if (index < nextTotal) nextItems.set(index, item);
        });

        trimCache(nextItems, viewRangeRef.current, nextTotal);
        commitItems(nextItems);
        commitTotal(nextTotal);
        commitLoadedInitial(true);
        requestMissingThumbnails(page.list);
      } catch {
        // The command wrapper already logged + toasted; this only avoids staying in loading after
        // a failed first request.
        if (
          options.token === requestTokenRef.current &&
          !loadedInitialRef.current
        ) {
          commitItems(new Map());
          commitTotal(0);
          commitLoadedInitial(true);
        }
      } finally {
        if (options.token === requestTokenRef.current) {
          removeLoadingRange(range);
          setLoading(false);
        }
      }
    },
    [
      addLoadingRange,
      commitItems,
      commitLoadedInitial,
      commitTotal,
      removeLoadingRange,
      requestMissingThumbnails,
      resetLoadingRanges,
    ],
  );

  const reload = useCallback(() => {
    const token = requestTokenRef.current + 1;
    requestTokenRef.current = token;
    resetLoadingRanges();
    if (!loadedInitialRef.current) {
      commitItems(new Map());
      commitTotal(0);
      commitLoadedInitial(false);
      setLoading(true);
    }
    viewRangeRef.current = {
      end: PAGE_SIZE - 1,
      start: 0,
    };

    void fetchRange(0, PAGE_SIZE - 1, {
      force: true,
      replace: true,
      token,
    });
  }, [
    commitItems,
    commitLoadedInitial,
    commitTotal,
    fetchRange,
    resetLoadingRanges,
  ]);

  const resetAndReload = useCallback(() => {
    const token = requestTokenRef.current + 1;
    requestTokenRef.current = token;
    resetLoadingRanges();
    commitItems(new Map());
    commitTotal(0);
    commitLoadedInitial(false);
    setLoading(true);
    viewRangeRef.current = {
      end: PAGE_SIZE - 1,
      start: 0,
    };

    void fetchRange(0, PAGE_SIZE - 1, {
      force: true,
      replace: true,
      token,
    });
  }, [
    commitItems,
    commitLoadedInitial,
    commitTotal,
    fetchRange,
    resetLoadingRanges,
  ]);

  /**
   * Refetches the cards around the view; the shown cards stay until the answer replaces them, so
   * the list does not blink to placeholders and remount.
   */
  const reloadCurrentRange = useCallback(() => {
    const token = requestTokenRef.current + 1;
    requestTokenRef.current = token;
    resetLoadingRanges();

    const { end, start } = viewRangeRef.current;
    void fetchRange(start - PRELOAD_ROWS, end + PRELOAD_ROWS, {
      force: true,
      replace: true,
      token,
    });
  }, [fetchRange, resetLoadingRanges]);

  const loadRange = useCallback(
    (startIndex: number, endIndex: number) => {
      viewRangeRef.current = {
        end: Math.max(startIndex, endIndex),
        start: Math.max(0, Math.min(startIndex, endIndex)),
      };

      void fetchRange(startIndex - PRELOAD_ROWS, endIndex + PRELOAD_ROWS, {
        token: requestTokenRef.current,
      });
    },
    [fetchRange],
  );

  const getItem = useCallback(
    (index: number) => {
      return items.get(index) ?? null;
    },
    [items],
  );

  const findItemById = useCallback(
    (id: string) => {
      for (const item of items.values()) {
        if (item.id === id) return item;
      }

      return null;
    },
    [items],
  );

  const getItemIndexById = useCallback(
    (id: string) => {
      for (const [index, item] of items) {
        if (item.id === id) return index;
      }

      return null;
    },
    [items],
  );

  const removeItemById = useCallback(
    (id: string) => {
      const removeIndex = getItemIndexById(id);
      if (removeIndex === null) return;

      const nextItems = new Map<number, ClipboardItem>();
      for (const [index, item] of itemsRef.current) {
        if (item.id === id) continue;

        nextItems.set(index > removeIndex ? index - 1 : index, item);
      }

      const nextTotal = Math.max(0, totalRef.current - 1);
      trimCache(nextItems, viewRangeRef.current, nextTotal);
      commitItems(nextItems);
      commitTotal(nextTotal);
      void fetchRange(
        viewRangeRef.current.start - PRELOAD_ROWS,
        viewRangeRef.current.end + PRELOAD_ROWS,
        {
          force: true,
          token: requestTokenRef.current,
        },
      );
    },
    [commitItems, commitTotal, fetchRange, getItemIndexById],
  );

  const patchItemById = useCallback(
    (id: string, patch: Partial<ClipboardItem>) => {
      const index = getItemIndexById(id);
      if (index === null) return;

      const current = itemsRef.current.get(index);
      if (!current) return;

      const nextItems = new Map(itemsRef.current);
      nextItems.set(index, { ...current, ...patch });
      commitItems(nextItems);
    },
    [commitItems, getItemIndexById],
  );

  useEffect(() => {
    recoverViewportRef.current = false;
    queryRef.current = {
      copyOrder: query.copyOrder,
      dateFilter: query.dateFilter,
      favorite: query.favorite,
      group: query.group,
      groupId: query.groupId,
      keyword: query.keyword,
      kind: query.kind,
      pinned: query.pinned,
      sort: query.sort,
      typeFilter: query.typeFilter,
    };
    if (query.copyOrder && location) {
      requestTokenRef.current += 1;
      resetLoadingRanges();
      const { index, offset, page } = location;
      viewRangeRef.current = { end: index, start: index };
      const next = new Map<number, ClipboardItem>();
      page.list.forEach((item, relativeIndex) => {
        next.set(offset + relativeIndex, item);
      });
      commitItems(next);
      setSeededLocationId(location.id);
      commitTotal(page.total);
      commitLoadedInitial(true);
      setLoading(false);
      requestMissingThumbnails(page.list);
      return;
    }

    setSeededLocationId(null);
    resetAndReload();
  }, [
    commitItems,
    commitLoadedInitial,
    commitTotal,
    location,
    requestMissingThumbnails,
    resetLoadingRanges,
    resetAndReload,
    query.copyOrder,
    query.dateFilter,
    query.favorite,
    query.group,
    query.groupId,
    query.keyword,
    query.kind,
    query.pinned,
    query.sort,
    query.typeFilter,
  ]);

  useEffect(() => {
    if (!recoverViewportRef.current) return;

    recoverViewportRef.current = false;
    const { end, start } = viewRangeRef.current;
    if (isRangeLoaded(items, { end, start })) return;

    void fetchRange(start, end, { token: requestTokenRef.current });
  }, [fetchRange, items]);

  return {
    findItemById,
    getItem,
    getItemIndexById,
    loadedInitial,
    loading,
    loadingMore: loadingRangeCount > 0 && loadedInitial,
    loadRange,
    patchItemById,
    reload,
    reloadCurrentRange,
    removeItemById,
    seededLocationId,
    total,
  };
};

/**
 * Whether a card shows a thumbnail Rust makes on request: an image item, or a files item whose
 * one image file is its preview.
 */
function hasThumbnailPreview(item: ClipboardItem) {
  return item.kind === "image" || item.filesPreviewKind === "imagePreview";
}

/**
 * Cache index of the item `id`, or `null` when the cache does not hold it.
 */
function findCachedIndex(items: Map<number, ClipboardItem>, id: string) {
  for (const [index, item] of items) {
    if (item.id === id) return index;
  }

  return null;
}

function normalizeFetchRange(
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

function isRangeLoaded(
  items: Map<number, ClipboardItem>,
  range: ClipboardItemsRange,
) {
  for (let index = range.start; index <= range.end; index += 1) {
    if (!items.has(index)) return false;
  }

  return true;
}

function hasCoveringLoadingRange(
  ranges: ClipboardItemsRange[],
  target: ClipboardItemsRange,
) {
  return ranges.some((range) => {
    return range.start <= target.start && range.end >= target.end;
  });
}

function trimCache(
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
