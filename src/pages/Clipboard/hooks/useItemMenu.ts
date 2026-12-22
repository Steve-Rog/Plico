import type { RefObject } from "react";
import { popupClipboardItemMenu } from "@/commands";
import type { ClipboardAction, ClipboardItem } from "@/types/clipboard";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { getAllowedClipboardActions, getItemActions } from "../lib/itemActions";
import type { useShelfSelection } from "./useShelfSelection";

/** A keyboard-opened menu starts this far below the card's top edge (CSS px). */
const MENU_ANCHOR_INSET = 24;

interface UseItemMenuOptions {
  canDeleteItem: (item: ClipboardItem) => boolean;
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
  /** Whether the view is a search or a collection, so a lone card can be shown in the history. */
  offersShowInHistory: boolean;
  selection: Pick<
    ReturnType<typeof useShelfSelection>,
    "isMultiSelected" | "multiIds"
  >;
  /** Where tickets open, from the settings; "" for nowhere. */
  ticketAddress: string;
}

/**
 * The card's context menu: which actions and "paste as" items it gets, also for the cards' own
 * right click, and the two menus opened from the keyboard, at the card instead of the cursor.
 */
export const useItemMenu = (options: UseItemMenuOptions) => {
  const {
    canDeleteItem,
    itemElementMapRef,
    offersShowInHistory,
    selection,
    ticketAddress,
  } = options;
  const { isMultiSelected, multiIds } = selection;

  /**
   * The multi-selection a card belongs to, for its menu's "paste as"; none for a lone card.
   */
  const getPasteAsIds = (id: string) => {
    if (multiIds.length < 2 || !isMultiSelected(id)) return void 0;

    return multiIds;
  };

  /**
   * Both menu entry points use the right-clicked card when it is outside a multi-selection.
   */
  const getMenuActions = (
    item: ClipboardItem,
    deletable: boolean,
  ): ClipboardAction[] => {
    const actions =
      getAllowedClipboardActions(
        getItemActions(item, ticketAddress),
        deletable,
      ) ?? [];
    if (!offersShowInHistory || getPasteAsIds(item.id)) return actions;

    return [...actions, "showInHistory"];
  };

  /**
   * Where a keyboard-opened menu goes: the top middle of the card, or the cursor when the card
   * is not rendered.
   */
  const getMenuAnchor = (item: ClipboardItem) => {
    const rect = itemElementMapRef.current
      .get(item.id)
      ?.getBoundingClientRect();

    return rect
      ? { x: rect.left + rect.width / 2, y: rect.top + MENU_ANCHOR_INSET }
      : void 0;
  };

  /**
   * Shift+F10 / the Menu key: the card's context menu, at the card instead of the cursor.
   */
  const openItemMenu = (item: ClipboardItem) => {
    const actions = getMenuActions(item, canDeleteItem(item));
    if (actions.length === 0) return;

    void popupClipboardItemMenu(
      item.id,
      [...actions],
      getItemGroupIds(item),
      item.isFavorite,
      item.isPinned,
      Boolean(item.note),
      { anchor: getMenuAnchor(item), pasteAsIds: getPasteAsIds(item.id) },
    );
  };

  /**
   * ⌥ / Alt+Enter: a menu of only the "paste as" formats, at the card. With a multi-selection
   * they convert the selected cards, as Enter pastes them: the menu's item is then a selected
   * card. Rust decides the formats and shows nothing when none applies.
   */
  const openPasteAsMenu = (item: ClipboardItem) => {
    const ids = multiIds.length > 0 ? multiIds : [item.id];
    const itemId = ids.includes(item.id) ? item.id : ids[0];

    void popupClipboardItemMenu(
      itemId,
      [],
      [],
      item.isFavorite,
      item.isPinned,
      Boolean(item.note),
      {
        anchor: getMenuAnchor(item),
        pasteAsIds: ids.length > 1 ? ids : [],
        pasteAsOnly: true,
      },
    );
  };

  return { getMenuActions, getPasteAsIds, openItemMenu, openPasteAsMenu };
};
