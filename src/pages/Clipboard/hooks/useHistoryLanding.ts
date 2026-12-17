import { type RefObject, useEffect, useRef } from "react";
import type { VirtuosoHandle } from "react-virtuoso";
import { exitCopyOrder } from "@/stores/clipboardView";
import type { ClipboardItem, HistoryItemLocation } from "@/types/clipboard";
import type { useHistoryNavigation } from "./useHistoryNavigation";
import type { useShelfSelection } from "./useShelfSelection";

interface UseHistoryLandingOptions
  extends Pick<
    ReturnType<typeof useHistoryNavigation>,
    "finishLanding" | "isHistoryJumpPending"
  > {
  getItem: (index: number) => ClipboardItem | null;
  loadRange: (start: number, end: number) => void;
  /** Where the jump goes; null outside copy order. */
  location: HistoryItemLocation | null;
  reloadCurrentRange: () => void;
  /** The location whose page is already in the list cache. */
  seededLocationId: string | null;
  selection: Pick<ReturnType<typeof useShelfSelection>, "setSelectedId">;
  virtuosoRef: RefObject<VirtuosoHandle | null>;
}

/**
 * The list side of "Show in History": once the located page is in the cache, selects the card and
 * centers it, then loads the cards around it and ends the jump.
 *
 * Call it after `useClipboardItems` and `useListRefresh`: the cache seed and the filter-change
 * selection reset must run before this effect.
 */
export const useHistoryLanding = (options: UseHistoryLandingOptions) => {
  const {
    finishLanding,
    getItem,
    isHistoryJumpPending,
    loadRange,
    location,
    reloadCurrentRange,
    seededLocationId,
    selection,
    virtuosoRef,
  } = options;
  const centeredLocationIdRef = useRef<string | null>(null);

  useEffect(() => {
    if (!location) {
      centeredLocationIdRef.current = null;
      return;
    }

    if (!isHistoryJumpPending()) return;

    const { id, index } = location;
    if (seededLocationId !== id) return;

    if (centeredLocationIdRef.current === id) {
      if (finishLanding(id)) {
        reloadCurrentRange();
      } else {
        loadRange(index, index);
      }
      return;
    }

    if (getItem(index)?.id !== id) {
      exitCopyOrder();
      return;
    }

    if (!virtuosoRef.current) return;

    centeredLocationIdRef.current = id;
    selection.setSelectedId(id);
    virtuosoRef.current.scrollToIndex({
      align: "center",
      behavior: "auto",
      index,
    });
  }, [
    finishLanding,
    getItem,
    isHistoryJumpPending,
    loadRange,
    location,
    reloadCurrentRange,
    seededLocationId,
    selection,
    virtuosoRef,
  ]);
};
