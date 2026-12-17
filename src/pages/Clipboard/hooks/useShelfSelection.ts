import { useUnmount } from "ahooks";
import { useEffect, useMemo, useRef, useState } from "react";
import { shelfSelectionState } from "@/stores/shelfSelection";
import type { ClipboardItem } from "@/types/clipboard";
import {
  extendMultiIds,
  getRangeIds,
  getSelectedIdAfterDelete,
  toggleMultiId,
  withoutMultiId,
} from "../lib/selection";

interface UseShelfSelectionOptions {
  findItemById: (id: string) => ClipboardItem | null;
  getItem: (index: number) => ClipboardItem | null;
  getItemIndexById: (id: string) => number | null;
  total: number;
}

/**
 * The highlighted card and the multi-selection of the list.
 *
 * Without an explicit selection the first visible card is the active one. The multi-selection
 * (Ctrl/Cmd+click toggles, Shift+click or Shift+arrow selects a range) keeps selection order,
 * which is the paste order.
 */
export const useShelfSelection = (options: UseShelfSelectionOptions) => {
  const { findItemById, getItem, getItemIndexById, total } = options;
  const [selectedId, setSelectedIdState] = useState<string | null>(null);
  /** First visible index when `holdActive` made the selection; null when the user did. */
  const heldAtRef = useRef<number | null>(null);
  const [multiIds, setMultiIds] = useState<string[]>([]);
  const multiIdSet = useMemo(() => {
    return new Set(multiIds);
  }, [multiIds]);
  const [firstVisibleIndex, setFirstVisibleIndexState] = useState(0);

  useEffect(() => {
    shelfSelectionState.multiCount = multiIds.length;
  }, [multiIds]);

  useUnmount(() => {
    shelfSelectionState.multiCount = 0;
  });

  const setSelectedId = (id: string | null) => {
    heldAtRef.current = null;
    setSelectedIdState(id);
  };

  /**
   * The selected item. Without an explicit selection, the first item of the visible range.
   */
  const getActiveItem = () => {
    if (total === 0) return null;

    if (selectedId === null) {
      return getItem(firstVisibleIndex) ?? getItem(0);
    }

    return findItemById(selectedId);
  };

  /**
   * Index of the highlighted card, for the ring and the keys: the first visible card without a
   * selection. Null with no cards, or when that card is not loaded (a placeholder has no ring).
   */
  const activeIndex = (() => {
    if (total === 0) return null;

    const index =
      selectedId === null ? firstVisibleIndex : getItemIndexById(selectedId);
    if (index === null || !getItem(index)) return null;

    return index;
  })();

  /**
   * Whether the card at `index` is the highlighted one.
   */
  const isActiveIndex = (index: number, id: string) => {
    return selectedId === null
      ? index === firstVisibleIndex
      : id === selectedId;
  };

  /**
   * Whether the card belongs to the multi-selection.
   */
  const isMultiSelected = (id: string) => {
    return multiIdSet.has(id);
  };

  /**
   * A card is about to arrive from the network: the active card stays active, so Enter never pastes
   * a text that another device just put first. `index` is the first visible card when the caller
   * knows better than the last render: a jump to the start reports both at once.
   */
  const holdActive = (index = firstVisibleIndex) => {
    if (selectedId !== null) return;

    const active = getItem(index);
    if (!active) return;

    heldAtRef.current = index;
    setSelectedIdState(active.id);
  };

  /**
   * Ends `holdActive`: without a choice of the user the first visible card is active again.
   */
  const releaseActive = () => {
    if (heldAtRef.current !== null) setSelectedId(null);
  };

  /**
   * Scrolling moves the active card, as long as the user did not choose one.
   */
  const setFirstVisibleIndex = (index: number) => {
    if (index !== heldAtRef.current) releaseActive();
    setFirstVisibleIndexState(index);
  };

  const toggleMultiSelected = (id: string) => {
    const anchorId = heldAtRef.current === null ? selectedId : null;

    setMultiIds((current) => {
      return toggleMultiId(current, id, anchorId);
    });
  };

  const extendMultiSelection = (fromId: string | null, toId: string) => {
    setMultiIds((current) => {
      return extendMultiIds(current, fromId, toId);
    });
  };

  /**
   * Shift+click: selects every loaded card between the highlighted one and `index`.
   */
  const selectRangeTo = (index: number, id: string) => {
    const anchorIndex =
      selectedId === null ? firstVisibleIndex : getItemIndexById(selectedId);

    setMultiIds(getRangeIds(getItem, anchorIndex, index, id));
  };

  /**
   * ⌘ / Ctrl+A: the given cards, in list order, become the multi-selection.
   */
  const selectMany = (ids: string[]) => {
    setMultiIds(ids);
  };

  /**
   * Drops the multi-selection; skips the state update (and the render) when it is already empty.
   */
  const clearMultiSelection = () => {
    setMultiIds((current) => {
      return current.length === 0 ? current : [];
    });
  };

  /**
   * An item left the list: drop it from the multi-selection.
   */
  const forgetMultiId = (id: string) => {
    setMultiIds((current) => {
      return withoutMultiId(current, id);
    });
  };

  /**
   * Before an item is removed: when it is the active one, move the selection to its neighbour.
   */
  const selectAfterDelete = (deletedId: string) => {
    const nextId = getSelectedIdAfterDelete(
      getItem,
      getItemIndexById,
      firstVisibleIndex,
      selectedId,
      deletedId,
    );
    // Another card went: a held selection stays a held one.
    if (nextId !== selectedId) setSelectedId(nextId);
  };

  return {
    activeIndex,
    clearMultiSelection,
    extendMultiSelection,
    firstVisibleIndex,
    forgetMultiId,
    getActiveItem,
    holdActive,
    isActiveIndex,
    isMultiSelected,
    multiIds,
    releaseActive,
    selectAfterDelete,
    selectedId,
    selectMany,
    selectRangeTo,
    setFirstVisibleIndex,
    setSelectedId,
    toggleMultiSelected,
  };
};
