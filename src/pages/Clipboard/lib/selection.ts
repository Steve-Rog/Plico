import type { ClipboardItem } from "@/types/clipboard";

type GetItem = (index: number) => ClipboardItem | null;
type GetItemIndexById = (id: string) => number | null;

/**
 * The next item index from the arrow key and the selected id.
 */
export function getNextKeyboardIndex(
  getItemIndexById: GetItemIndexById,
  firstVisibleIndex: number,
  selectedId: string | null,
  total: number,
  key: string,
) {
  const selectedIndex =
    selectedId === null ? null : getItemIndexById(selectedId);
  const currentIndex = selectedIndex ?? firstVisibleIndex;

  if (key === "ArrowUp") {
    return Math.max(0, currentIndex - 1);
  }

  return Math.min(total - 1, currentIndex + 1);
}

/**
 * After deleting the active item, select the next one; at the end, the previous one.
 * A context-menu delete of a non-active item keeps the current selection, no unexpected jump.
 */
export function getSelectedIdAfterDelete(
  getItem: GetItem,
  getItemIndexById: GetItemIndexById,
  activeFallbackIndex: number,
  selectedId: string | null,
  deletedId: string,
) {
  const deletedIndex = getItemIndexById(deletedId);
  if (deletedIndex === null) return selectedId;

  const activeId =
    selectedId ?? getItem(activeFallbackIndex)?.id ?? getItem(0)?.id ?? null;

  if (activeId !== deletedId) return selectedId;

  const nextItem = getItem(deletedIndex + 1) ?? getItem(deletedIndex - 1);

  return nextItem?.id ?? null;
}

/**
 * Adds the item to the multi-selection, or removes it when already selected. The first toggle
 * also takes in the currently highlighted card (`anchorId`) so Ctrl+click extends that selection.
 */
export function toggleMultiId(
  current: string[],
  id: string,
  anchorId: string | null,
) {
  if (current.includes(id)) {
    return current.filter((value) => {
      return value !== id;
    });
  }

  const anchor = current.length === 0 ? anchorId : null;
  if (anchor !== null && anchor !== id) return [anchor, id];

  return [...current, id];
}

/**
 * Shift+arrow: starts (or grows) the multi-selection with the highlighted card and the one moved
 * to; moving back over the last added card shrinks it.
 */
export function extendMultiIds(
  current: string[],
  fromId: string | null,
  toId: string,
) {
  const base = current.length > 0 || fromId === null ? current : [fromId];

  if (base.length >= 2 && base[base.length - 2] === toId) {
    return base.slice(0, -1);
  }

  return base.includes(toId) ? base : [...base, toId];
}

/**
 * Shift+click: every loaded card between the anchor and `index`, in the direction of the click.
 * Without an anchor only the clicked card.
 */
export function getRangeIds(
  getItem: GetItem,
  anchorIndex: number | null | undefined,
  index: number,
  id: string,
) {
  if (anchorIndex === null || anchorIndex === void 0) return [id];

  const from = Math.min(anchorIndex, index);
  const to = Math.max(anchorIndex, index);
  const ids: string[] = [];
  for (let position = from; position <= to; position++) {
    const rangeItem = getItem(position);
    if (rangeItem) ids.push(rangeItem.id);
  }

  return anchorIndex <= index ? ids : ids.reverse();
}

/**
 * Removes one id from the multi-selection; keeps the same array when it is not there, so the
 * state update renders nothing.
 */
export function withoutMultiId(current: string[], id: string) {
  if (!current.includes(id)) return current;

  return current.filter((value) => {
    return value !== id;
  });
}
