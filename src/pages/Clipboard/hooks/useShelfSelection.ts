import { useUnmount } from "ahooks";
import { useEffect, useRef, useState } from "react";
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
  /** The selection was made by `holdActive`, not by the user. */
  const heldRef = useRef(false);
  const [multiIds, setMultiIds] = useState<string[]>([]);
  const [firstVisibleIndex, setFirstVisibleIndexState] = useState(0);

  useEffect(() => {
    shelfSelectionState.multiCount = multiIds.length;
  }, [multiIds]);

  useUnmount(() => {
    shelfSelectionState.multiCount = 0;
  });

  const setSelectedId = (id: string | null) => {
    heldRef.current = false;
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
   * Whether the card at `index` is the highlighted one.
   */
  const isActiveIndex = (index: number, id: string) => {
    return selectedId === null
      ? index === firstVisibleIndex
      : id === selectedId;
  };

  /**
   * A card is about to arrive from the network: the active card stays active, so Enter never pastes
   * a text that another device just put first.
   */
  const holdActive = () => {
    if (selectedId !== null) return;

    const active = getActiveItem();
    if (!active) return;

    heldRef.current = true;
    setSelectedIdState(active.id);
  };

  /**
   * Ends `holdActive`: without a choice of the user the first visible card is active again.
   */
  const releaseActive = () => {
    if (heldRef.current) setSelectedId(null);
  };

  /**
   * Scrolling moves the active card, as long as the user did not choose one.
   */
  const setFirstVisibleIndex = (index: number) => {
    if (index !== firstVisibleIndex) releaseActive();
    setFirstVisibleIndexState(index);
  };

  const toggleMultiSelected = (id: string) => {
    const anchorId = heldRef.current ? null : selectedId;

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
    setSelectedId(
      getSelectedIdAfterDelete(
        getItem,
        getItemIndexById,
        firstVisibleIndex,
        selectedId,
        deletedId,
      ),
    );
  };

  return {
    clearMultiSelection,
    extendMultiSelection,
    firstVisibleIndex,
    forgetMultiId,
    getActiveItem,
    holdActive,
    isActiveIndex,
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
