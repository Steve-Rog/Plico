import { type RefObject, useState } from "react";
import type { VirtuosoHandle } from "react-virtuoso";
import { hideWindow, restoreDeletedClipboardItem } from "@/commands";
import { WINDOW_LABEL } from "@/constants/windows";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { clipboardViewState } from "@/stores/clipboardView";
import type { ClipboardItem } from "@/types/clipboard";
import { isEditableElement } from "@/utils/editableTarget";
import { isMac } from "@/utils/is";
import {
  getSearchField,
  isCompositionKey,
  searchFieldHasSelection,
  searchFieldHasText,
} from "@/utils/typeToSearch";
import { getOpenClipboardAction } from "../lib/itemActions";
import { getNextKeyboardIndex } from "../lib/selection";
import {
  buildCommandLetterActions,
  hasCommandModifier,
  type ListKeyContext,
  resolveListKey,
} from "../lib/shelfKeymap";
import type { PreviewSession } from "./previewController";
import type { useItemActions } from "./useItemActions";
import type { useShelfSelection } from "./useShelfSelection";

interface UseShelfKeyboardOptions {
  actions: ReturnType<typeof useItemActions>;
  closePreview: (reason: string) => void;
  getItem: (index: number) => ClipboardItem | null;
  getItemIndexById: (id: string) => number | null;
  handleKeyboardPreviewMove: (item: ClipboardItem) => void;
  handlePreviewSpaceDown: (event: KeyboardEvent) => void;
  isShelf: boolean;
  keyword: string;
  loadRange: (start: number, end: number) => void;
  previewSession: PreviewSession | null;
  selection: ReturnType<typeof useShelfSelection>;
  total: number;
  virtuosoRef: RefObject<VirtuosoHandle | null>;
}

/**
 * The list's keyboard: maps each key (DOM event on macOS, `keyboard://nav` from the Rust hook on
 * Windows) to a shortcut with `resolveListKey`, then runs it on the active card.
 *
 * Also tracks whether the command modifier and Shift are held: on Windows the shelf has no
 * focus, so mouse events carry no modifiers and the hook-reported state stands in for them.
 */
export const useShelfKeyboard = (options: UseShelfKeyboardOptions) => {
  const {
    actions,
    closePreview,
    getItem,
    getItemIndexById,
    handleKeyboardPreviewMove,
    handlePreviewSpaceDown,
    isShelf,
    keyword,
    loadRange,
    previewSession,
    selection,
    total,
    virtuosoRef,
  } = options;
  const [isModifierPressed, setIsModifierPressed] = useState(false);
  const [isShiftPressed, setIsShiftPressed] = useState(false);
  const shelfShortcuts = useShelfShortcuts();

  const commandLetters = buildCommandLetterActions(shelfShortcuts);

  /**
   * Forgets the held keys: a shortcut that hides the shelf while they are down never gets their
   * key up.
   */
  const resetModifiers = () => {
    setIsShiftPressed(false);
    setIsModifierPressed(false);
  };

  /**
   * ESC closes one layer at a time: preview, multi-selection, pinboard, category, app filter,
   * date filter, then the window.
   */
  const closeTopEscapeLayer = () => {
    if (previewSession !== null) {
      closePreview("escape");
      return;
    }

    if (selection.multiIds.length > 0) {
      selection.clearMultiSelection();
      return;
    }

    if (clipboardViewState.groupId !== null) {
      clipboardViewState.groupId = null;
      return;
    }

    if (clipboardViewState.category !== null) {
      clipboardViewState.category = null;
      return;
    }

    if (clipboardViewState.appFilter !== null) {
      clipboardViewState.appFilter = null;
      return;
    }

    if (clipboardViewState.dateFilter !== null) {
      clipboardViewState.dateFilter = null;
      return;
    }

    void hideWindow(WINDOW_LABEL.CLIPBOARD);
  };

  /**
   * Arrow keys: select the neighbour card and scroll to it; Shift in the shelf grows or shrinks
   * the multi-selection, a plain arrow goes back to a single selection, as in Paste.
   */
  const navigate = (direction: -1 | 1, shiftKey: boolean) => {
    const nextIndex = getNextKeyboardIndex(
      getItemIndexById,
      selection.firstVisibleIndex,
      selection.selectedId,
      total,
      direction === -1 ? "ArrowUp" : "ArrowDown",
    );
    const next = getItem(nextIndex);
    if (!next) {
      loadRange(nextIndex, nextIndex);
      return;
    }

    if (isShelf && (shiftKey || isShiftPressed)) {
      selection.extendMultiSelection(
        selection.getActiveItem()?.id ?? null,
        next.id,
      );
    } else {
      selection.clearMultiSelection();
    }

    selection.setSelectedId(next.id);
    virtuosoRef.current?.scrollIntoView({
      behavior: "smooth",
      index: nextIndex,
    });

    handleKeyboardPreviewMove(next);
  };

  /**
   * Facts about the page the key map needs: what the event target is and what is typed.
   */
  const readKeyContext = (event: KeyboardEvent): ListKeyContext => {
    const searchField = getSearchField(event.target);
    const searchHasText = Boolean(
      searchField && searchFieldHasText(searchField),
    );

    return {
      commandLetters,
      hasItems: total > 0,
      isMac,
      isShelf,
      nativeCopy: shouldUseNativeCopy(event),
      typingQuery: keyword.length > 0 || searchHasText,
      // The empty search box is focused only for type-to-search: ⌘Z there still undoes a delete.
      undoInTextField:
        isEditableElement(event.target) && (!searchField || searchHasText),
    };
  };

  /**
   * Order: composition keys belong to the search box, Shift only updates the held state, an open
   * note editor owns every key, then the key map decides. Every shortcut calls `preventDefault`
   * except Space (the preview controller decides) and ⌘O without an open action for the card.
   */
  const handleKeyDown = (event: KeyboardEvent) => {
    // Keys of an IME / dead-key composition belong to the search box (Enter commits, arrows pick).
    if (isCompositionKey(event)) return;

    if (event.key === "Shift") {
      setIsShiftPressed(true);

      return;
    }

    // An open editor owns the keyboard: Enter must not paste, Esc must not hide the shelf.
    if (actions.noteTarget) return;

    setIsModifierPressed(hasCommandModifier(event, isMac));

    const action = resolveListKey(event, readKeyContext(event));
    if (!action) return;

    if (action.id === "previewSelected") {
      handlePreviewSpaceDown(event);
      return;
    }

    if (action.id === "openSelected") {
      const activeItem = selection.getActiveItem();
      const openAction = activeItem
        ? getOpenClipboardAction(activeItem.availableActions)
        : void 0;
      if (!activeItem || !openAction) return;

      event.preventDefault();
      void actions.open(activeItem, openAction);
      return;
    }

    event.preventDefault();

    if (action.id === "closePreviewFilterWindow") {
      closeTopEscapeLayer();
      return;
    }

    if (action.id === "undoDelete") {
      void restoreDeletedClipboardItem();
      return;
    }

    if (action.id === "navigate") {
      navigate(action.direction, event.shiftKey);
      return;
    }

    if (action.id === "pasteSelected" && selection.multiIds.length > 0) {
      const ids = selection.multiIds;

      selection.clearMultiSelection();
      void actions.pasteMany(ids, action.plain);
      return;
    }

    const activeItem = selection.getActiveItem();
    if (!activeItem) return;

    switch (action.id) {
      case "pasteSelected":
        actions.paste(activeItem.id, action.plain, "enterPaste");
        return;
      case "deleteSelected":
        actions.remove(activeItem.id);
        return;
      case "copySelected":
        actions.copy(activeItem.id, false, "shortcutCopy");
        return;
      case "favoriteSelected":
        actions.toggleFavorite(activeItem.id);
        return;
      case "pinSelected":
        actions.togglePinned(activeItem.id);
        return;
      case "editSelected":
        void actions.openTextEdit(activeItem, "shortcutEditText");
        return;
      case "noteSelected":
        actions.openNote(activeItem, "shortcutNote");
        return;
    }
  };

  useKeyboardEvent("keydown", handleKeyDown);

  const handleKeyUp = (event: KeyboardEvent) => {
    if (event.key === "Shift") {
      setIsShiftPressed(false);

      return;
    }

    setIsModifierPressed(hasCommandModifier(event, isMac));
  };

  useKeyboardEvent("keyup", handleKeyUp);

  return { isModifierPressed, isShiftPressed, resetModifiers };
};

/**
 * Whether Cmd/Ctrl+C should be left to the browser's own copy (inputs or a text selection).
 */
function shouldUseNativeCopy(event: KeyboardEvent) {
  const target = event.target;
  const searchField = getSearchField(target);
  if (searchField) return searchFieldHasSelection(searchField);

  if (isEditableElement(target)) return true;

  const selection = window.getSelection();

  return Boolean(selection && !selection.isCollapsed);
}
