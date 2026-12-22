import { useCallback, useEffect, useRef, useState } from "react";
import { listClipboardItems } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";

/** Mini cards loaded at a time. */
const OVERVIEW_PAGE = 120;
/** Most cards loaded at once to reach the highlighted one; further ones open at the start. */
const MAX_FIRST_LOAD = 600;

/**
 * The cards of the overview, from the first of the view and in list order: a page at a time as it
 * scrolls, all of the loaded ones again when the list changes.
 */
export const useOverviewItems = (
  query: ClipboardItemQuery,
  total: number,
  activeIndex: number,
) => {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const itemsRef = useRef(items);
  const requestRef = useRef(0);
  const isLoadingMoreRef = useRef(false);
  const queryKey = JSON.stringify(query);

  const load = useCallback(
    async (offset: number, limit: number) => {
      requestRef.current += 1;
      const request = requestRef.current;

      try {
        const page = await listClipboardItems({
          ...(JSON.parse(queryKey) as ClipboardItemQuery),
          limit,
          offset,
        });
        if (request !== requestRef.current) return;

        itemsRef.current = [...itemsRef.current.slice(0, offset), ...page.list];
        setItems(itemsRef.current);
      } catch {
        // `call` already reported the reason.
      }
    },
    [queryKey],
  );

  const reload = useCallback(() => {
    void load(0, Math.max(OVERVIEW_PAGE, itemsRef.current.length));
  }, [load]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new count reloads; the highlighted card only sizes the first load
  useEffect(() => {
    if (itemsRef.current.length > 0) {
      reload();
      return;
    }

    void load(
      0,
      activeIndex < MAX_FIRST_LOAD
        ? activeIndex + OVERVIEW_PAGE
        : OVERVIEW_PAGE,
    );
  }, [load, reload, total]);

  useTauriListen(TAURI_EVENT.CLIPBOARD_UPDATED, reload);

  const loadMore = async () => {
    const { length } = itemsRef.current;
    if (isLoadingMoreRef.current || length === 0 || length >= total) return;

    isLoadingMoreRef.current = true;
    await load(length, OVERVIEW_PAGE);
    isLoadingMoreRef.current = false;
  };

  return { items, loadMore };
};
