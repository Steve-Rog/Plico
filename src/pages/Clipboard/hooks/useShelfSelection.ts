import { useUnmount } from "ahooks";
import { useEffect, useState } from "react";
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
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [multiIds, setMultiIds] = useState<string[]>([]);
  const [firstVisibleIndex, setFirstVisibleIndex] = useState(0);

  useEffect(() => {
    shelfSelectionState.multiCount = multiIds.length;
  }, [multiIds]);

  useUnmount(() => {
    shelfSelectionState.multiCount = 0;
  });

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

  const toggleMultiSelected = (id: string) => {
    setMultiIds((current) => {
      return toggleMultiId(current, id, selectedId);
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
    isActiveIndex,
    multiIds,
    selectAfterDelete,
    selectedId,
    selectMany,
    selectRangeTo,
    setFirstVisibleIndex,
    setSelectedId,
    toggleMultiSelected,
  };
};
