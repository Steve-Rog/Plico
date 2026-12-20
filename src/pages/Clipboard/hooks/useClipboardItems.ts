import { useCallback, useEffect, useRef, useState } from "react";
import { ensureImageThumbnail, listClipboardItems } from "@/commands";
import type {
  ClipboardItem,
  ClipboardItemQuery,
  HistoryItemLocation,
} from "@/types/clipboard";

import { findArrivals, mapIds } from "../lib/cardMotion";
import {
  type ClipboardItemsRange,
  cachedPositionsChanged,
  findCachedIndex,
  hasCoveringLoadingRange,
  hasThumbnailPreview,
  isRangeLoaded,
  mergeCachedPage,
  normalizeFetchRange,
  PAGE_SIZE,
  seedLocationItems,
  trimCache,
} from "../lib/itemCache";

const PRELOAD_ROWS = 30;

/**
 * What the last change of the cached cards was: `"list"` when the list itself changed (a card
 * removed, a reload of the view), `"page"` when a load put cards in new places (a page that
 * contradicts the cache, a history jump). Only `"list"` changes move cards; `arrivals` are the ids
 * that came in among the cards in view (`before` is the view only, so a card pinned from out of view
 * arrives, and so does the card that enters at the edge after a delete). Pages that only fill the
 * cache and patches leave it alone.
 */
export interface ListChange {
  arrivals: Set<string>;
  kind: "list" | "page";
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
  const viewEpochRef = useRef(0);
  const viewRangeRef = useRef<ClipboardItemsRange>({
    end: PAGE_SIZE - 1,
    start: 0,
  });
  const thumbnailRequestsRef = useRef(new Set<string>());
  const thumbnailQueueRef = useRef<string[]>([]);
  const activeThumbnailRef = useRef<string>(void 0);
  const recoverViewportRef = useRef(false);
  const lastChangeRef = useRef<ListChange>({
    arrivals: new Set(),
    kind: "page",
  });

  const [items, setItems] = useState(() => {
    return new Map<number, ClipboardItem>();
  });
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [loadedInitial, setLoadedInitial] = useState(false);
  const [loadedOrder, setLoadedOrder] = useState({
    copyOrder: query.copyOrder,
    sort: query.sort,
  });
  const [loadingRangeCount, setLoadingRangeCount] = useState(0);
  const [seededLocationId, setSeededLocationId] = useState<string | null>(null);
  const [viewEpoch, setViewEpoch] = useState(0);

  const commitItems = useCallback((nextItems: Map<number, ClipboardItem>) => {
    itemsRef.current = nextItems;
    setItems(nextItems);
  }, []);

  const commitTotal = useCallback((nextTotal: number) => {
    totalRef.current = nextTotal;
    setTotal(nextTotal);
  }, []);

  /**
   * A first page after an empty cache (`false` → `true`) starts a new view: `viewEpoch` grows by
   * one. A reload of the shown view keeps `loadedInitial`, so it never does. The order follows
   * the loaded rows, including a history jump that replaces them with a preloaded page.
   */
  const commitLoadedInitial = useCallback((nextLoadedInitial: boolean) => {
    if (nextLoadedInitial) {
      if (!loadedInitialRef.current) {
        viewEpochRef.current += 1;
        setViewEpoch(viewEpochRef.current);
      }

      const { copyOrder, sort } = queryRef.current;
      setLoadedOrder((previous) => {
        return previous.copyOrder === copyOrder && previous.sort === sort
          ? previous
          : { copyOrder, sort };
      });
    }

    loadedInitialRef.current = nextLoadedInitial;
    setLoadedInitial(nextLoadedInitial);
  }, []);

  /**
   * Records the kind of the change about to be committed; call it before `commitItems`, while
   * `itemsRef` still holds the cards before the change.
   */
  const noteChange = useCallback(
    (kind: ListChange["kind"], nextItems: Map<number, ClipboardItem>) => {
      const arrivals =
        kind === "list"
          ? findArrivals(
              mapIds(itemsRef.current, viewRangeRef.current),
              mapIds(nextItems),
            )
          : new Set<string>();
      lastChangeRef.current = { arrivals, kind };
    },
    [],
  );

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
    if (activeThumbnailRef.current) return;

    try {
      let id = thumbnailQueueRef.current.shift();
      while (id !== void 0) {
        activeThumbnailRef.current = id;
        await fillThumbnail(id);
        id = thumbnailQueueRef.current.shift();
      }
    } finally {
      activeThumbnailRef.current = void 0;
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
          !options.replace &&
          (nextTotal !== totalRef.current ||
            cachedPositionsChanged(itemsRef.current, page.list, range.start));

        if (shifted) {
          requestTokenRef.current += 1;
          resetLoadingRanges();
          recoverViewportRef.current = true;
          setLoading(false);
        }

        const nextItems = mergeCachedPage(
          itemsRef.current,
          page.list,
          range.start,
          nextTotal,
          options.replace || shifted,
        );

        trimCache(nextItems, viewRangeRef.current, nextTotal);
        // A page that only fills the cache moves no card: it leaves the last change alone, so a
        // removal waiting for its render still moves the cards.
        if (options.replace || shifted) {
          noteChange(options.replace ? "list" : "page", nextItems);
        }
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
      noteChange,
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
      return findCachedIndex(items, id);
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
      noteChange("list", nextItems);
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
    [commitItems, commitTotal, fetchRange, getItemIndexById, noteChange],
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
      const { index, page } = location;
      viewRangeRef.current = { end: index, start: index };
      const seeded = seedLocationItems(location);
      noteChange("page", seeded);
      commitItems(seeded);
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
    noteChange,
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
    isThumbnailPending: (id: string) => {
      return (
        activeThumbnailRef.current === id ||
        thumbnailQueueRef.current.includes(id)
      );
    },
    lastChangeRef,
    loadedInitial,
    loadedOrder,
    loading,
    loadingMore: loadingRangeCount > 0 && loadedInitial,
    loadRange,
    patchItemById,
    reload,
    reloadCurrentRange,
    removeItemById,
    seededLocationId,
    total,
    viewEpoch,
  };
};
