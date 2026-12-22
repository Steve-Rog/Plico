import { type RefObject, useEffect, useRef, useState } from "react";
import type { VirtuosoHandle } from "react-virtuoso";
import { getVersion } from "valtio/vanilla";
import { hideWindow, restoreDeletedClipboardItem } from "@/commands";
import { WINDOW_LABEL } from "@/constants/windows";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { clearViewFilter, clipboardViewState } from "@/stores/clipboardView";
import type { ClipboardItem } from "@/types/clipboard";
import { isEditableElement } from "@/utils/editableTarget";
import { isMac } from "@/utils/is";
import {
  getSearchField,
  isCaretInSearch,
  isCompositionKey,
  searchFieldHasSelection,
} from "@/utils/typeToSearch";
import type { OverviewHandle } from "../components/List/Overview";
import type { FlipSecret } from "../lib/cardFlip";
import { getItemActions, getOpenClipboardAction } from "../lib/itemActions";
import type { OverviewMove } from "../lib/overview";
import { getNextKeyboardIndex } from "../lib/selection";
import {
  buildCommandLetterActions,
  hasCommandModifier,
  type ListKeyAction,
  type ListKeyContext,
  resolveListKey,
} from "../lib/shelfKeymap";
import type { PreviewSession } from "./previewController";
import type { useCardFlip } from "./useCardFlip";
import type { useItemActions } from "./useItemActions";
import type { useShelfSelection } from "./useShelfSelection";

interface UseShelfKeyboardOptions {
  actions: ReturnType<typeof useItemActions>;
  closePreview: (reason: string) => void;
  flip: Pick<ReturnType<typeof useCardFlip>, "handleKey" | "open">;
  getItem: (index: number) => ClipboardItem | null;
  getItemIndexById: (id: string) => number | null;
  /** How many cards one PgUp / PgDn moves: about the cards in view. */
  getPageSize: () => number;
  handleKeyboardPreviewMove: (item: ClipboardItem) => void;
  handlePreviewSpaceDown: (event: KeyboardEvent) => void;
  isHistoryJumpPending: () => boolean;
  keyword: string;
  loadRange: (start: number, end: number) => void;
  /** The ids ⌘ / Ctrl+A selects: the first cards of the whole view, not only the loaded ones. */
  loadSelectAllIds: () => Promise<string[]>;
  /** Shift+F10 / the Menu key: the card's context menu, shown at the card. */
  openItemMenu: (item: ClipboardItem) => void;
  /**
   * ⌥ / Alt+Enter or ←/→ with several cards selected: a menu of the "paste as" formats, at the
   * card.
   */
  openPasteAsMenu: (item: ClipboardItem) => void;
  /** Set while the overview is shown: it takes the keys. */
  overviewRef: RefObject<OverviewHandle | null>;
  /** Home / End / PgUp / PgDn: from the highlighted card's index to the target's. */
  onJump: (from: number, to: number) => void;
  previewSession: PreviewSession | null;
  /** Sensitive cards are masked: turned, they show dust instead of the text. */
  /** The user is reading this masked card. */
  isSecretHeld: (id: string) => boolean;
  redactSecrets: boolean;
  /** Space on a masked card: its text, on the card, while the key is held. */
  revealSecret: (id: string) => Promise<void>;
  selection: ReturnType<typeof useShelfSelection>;
  /** Where tickets open, from the settings; "" for nowhere. */
  ticketAddress: string;
  toggleOverview: () => void;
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
    flip,
    getItem,
    getItemIndexById,
    getPageSize,
    handleKeyboardPreviewMove,
    handlePreviewSpaceDown,
    isHistoryJumpPending,
    keyword,
    loadRange,
    loadSelectAllIds,
    onJump,
    openItemMenu,
    openPasteAsMenu,
    overviewRef,
    previewSession,
    isSecretHeld,
    redactSecrets,
    revealSecret,
    selection,
    ticketAddress,
    toggleOverview,
    total,
    virtuosoRef,
  } = options;
  const [isModifierPressed, setIsModifierPressed] = useState(false);
  const [isShiftPressed, setIsShiftPressed] = useState(false);
  /**
   * A Home / End / page target the list had not loaded yet, selected once it arrives; with the
   * query and count it was meant for, since a new query or clip shifts the indexes.
   */
  const pendingJumpRef = useRef<PendingJump | null>(null);
  const shelfShortcuts = useShelfShortcuts();

  useEffect(() => {
    const pending = pendingJumpRef.current;
    if (pending === null) return;

    if (
      isHistoryJumpPending() ||
      pending.viewVersion !== getVersion(clipboardViewState) ||
      pending.total !== total
    ) {
      pendingJumpRef.current = null;
      return;
    }

    const item = getItem(pending.index);
    if (!item) return;

    pendingJumpRef.current = null;
    selection.setSelectedId(item.id);
    handleKeyboardPreviewMove(item);
  }, [
    getItem,
    handleKeyboardPreviewMove,
    isHistoryJumpPending,
    selection.setSelectedId,
    total,
  ]);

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
      clearViewFilter("groupId");
      return;
    }

    if (clipboardViewState.category !== null) {
      clearViewFilter("category");
      return;
    }

    if (clipboardViewState.appFilter !== null) {
      clearViewFilter("appFilter");
      return;
    }

    if (clipboardViewState.dateFilter !== null) {
      clearViewFilter("dateFilter");
      return;
    }

    void hideWindow(WINDOW_LABEL.CLIPBOARD);
  };

  /**
   * Arrow keys: select the neighbour card and scroll to it; Shift grows or shrinks the
   * multi-selection, a plain arrow goes back to a single selection, as in Paste. A held arrow
   * scrolls at once: every repeat would restart the smooth scroll before it moves, so the list
   * would stand still and the ring leave the screen.
   */
  const navigate = (
    direction: -1 | 1,
    shiftKey: boolean,
    isRepeat: boolean,
  ) => {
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

    if (shiftKey || isShiftPressed) {
      selection.extendMultiSelection(
        selection.getActiveItem()?.id ?? null,
        next.id,
      );
    } else {
      selection.clearMultiSelection();
    }

    selection.setSelectedId(next.id);
    virtuosoRef.current?.scrollIntoView({
      behavior: isRepeat ? "auto" : "smooth",
      index: nextIndex,
    });

    handleKeyboardPreviewMove(next);
  };

  /**
   * Home / End / PgUp / PgDn: a plain move to a far card (the multi-selection is dropped). A card
   * the list has not loaded is selected when it arrives.
   */
  const jumpTo = (index: number) => {
    if (total === 0) return;

    const target = Math.max(0, Math.min(total - 1, index));

    onJump(getActiveIndex(), target);
    selection.clearMultiSelection();
    virtuosoRef.current?.scrollToIndex({ align: "center", index: target });

    const next = getItem(target);
    if (!next) {
      pendingJumpRef.current = {
        index: target,
        total,
        viewVersion: getVersion(clipboardViewState),
      };
      loadRange(target, target);
      return;
    }

    pendingJumpRef.current = null;
    selection.setSelectedId(next.id);
    handleKeyboardPreviewMove(next);
  };

  /**
   * The index of the highlighted card (the first visible one without a selection).
   */
  const getActiveIndex = () => {
    return selection.activeIndex ?? selection.firstVisibleIndex;
  };

  /**
   * ⌘ / Ctrl+A: every card of the view (up to the Rust cap) joins the multi-selection.
   */
  const selectAll = async () => {
    const viewVersion = getVersion(clipboardViewState);
    try {
      const ids = await loadSelectAllIds();
      if (
        ids.length > 0 &&
        !isHistoryJumpPending() &&
        viewVersion === getVersion(clipboardViewState)
      ) {
        selection.selectMany(ids);
      }
    } catch {
      // `call` already reported the reason.
    }
  };

  /**
   * Facts about the page the key map needs: what the event target is and what is typed.
   */
  const readKeyContext = (event: KeyboardEvent): ListKeyContext => {
    const searchField = getSearchField(event.target);
    const searchHasText = isCaretInSearch(event);
    // The empty search box is focused only for type-to-search: ⌘Z / ⌘A there still act on cards.
    const textFieldInUse =
      isEditableElement(event.target) && (!searchField || searchHasText);

    return {
      caretInSearch: searchHasText,
      commandLetters,
      hasItems: total > 0,
      isMac,
      nativeCopy: shouldUseNativeCopy(event),
      nativeSelectAll: textFieldInUse,
      typingQuery: keyword.length > 0 || searchHasText,
      undoInTextField: textFieldInUse,
    };
  };

  /**
   * The overview's keys: arrows move among the mini cards, Enter or Space goes to the card, Esc and
   * the key that opened it close it. The others would act on a card that is out of sight.
   */
  const runOverviewKey = (
    overview: OverviewHandle,
    action: ListKeyAction,
    event: KeyboardEvent,
  ) => {
    switch (action.id) {
      case "navigate": {
        const move = OVERVIEW_ARROWS[event.key];
        if (move) overview.move(move);
        return;
      }
      case "jump":
        overview.move(action.to);
        return;
      case "page":
        overview.move(action.direction === -1 ? "pageUp" : "pageDown");
        return;
      case "pasteSelected":
      case "previewSelected":
        if (!event.repeat) overview.pick();
        return;
      case "closePreviewFilterWindow":
      case "toggleOverview":
        if (!event.repeat) toggleOverview();
        return;
    }
  };

  /**
   * Order: composition keys belong to the search box, Shift only updates the held state, then the
   * key map decides; an open dialog already took every key in `useKeyboardEvent`. Every shortcut
   * calls `preventDefault` except Space (the preview controller decides) and ⌘O without an open
   * action for the card.
   */
  const handleKeyDown = (event: KeyboardEvent) => {
    // Keys of an IME / dead-key composition belong to the search box (Enter commits, arrows pick).
    if (isCompositionKey(event)) return;

    if (event.key === "Shift") {
      setIsShiftPressed(true);

      return;
    }

    setIsModifierPressed(hasCommandModifier(event, isMac));

    // A turned card takes the keys first: arrows change its format, Enter pastes it.
    if (!overviewRef.current && flip.handleKey(event)) return;

    const action = resolveListKey(event, readKeyContext(event));
    if (!action) return;

    if (isHistoryJumpPending() && action.id !== "closePreviewFilterWindow") {
      event.preventDefault();
      return;
    }

    if (overviewRef.current) {
      event.preventDefault();
      runOverviewKey(overviewRef.current, action, event);
      return;
    }

    if (
      clipboardViewState.copyOrder &&
      action.id === "pasteSelected" &&
      event.repeat
    ) {
      event.preventDefault();
      return;
    }

    // Any other key wins over a jump still waiting for its card.
    pendingJumpRef.current = null;

    if (action.id === "previewSelected") {
      const activeItem = selection.getActiveItem();
      if (
        activeItem?.kind === "text" &&
        activeItem.isSensitive &&
        redactSecrets
      ) {
        event.preventDefault();
        if (event.repeat) return;

        closePreview("revealSecret");
        void revealSecret(activeItem.id);
        return;
      }

      handlePreviewSpaceDown(event);
      return;
    }

    if (action.id === "openSelected") {
      const activeItem = selection.getActiveItem();
      const openAction = activeItem
        ? getOpenClipboardAction(getItemActions(activeItem, ticketAddress))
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

    if (action.id === "toggleOverview") {
      if (!event.repeat) toggleOverview();
      return;
    }

    if (action.id === "undoDelete") {
      void restoreDeletedClipboardItem();
      return;
    }

    if (action.id === "navigate") {
      navigate(action.direction, event.shiftKey, event.repeat);
      return;
    }

    if (action.id === "jump") {
      jumpTo(action.to === "first" ? 0 : total - 1);
      return;
    }

    if (action.id === "page") {
      jumpTo(getActiveIndex() + action.direction * getPageSize());
      return;
    }

    if (action.id === "selectAll") {
      void selectAll();
      return;
    }

    // A held ⌥ / Alt+Enter must not reopen the menu (or paste) on every auto-repeat.
    if (action.id === "pasteAsMenu" && event.repeat) return;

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
        if (event.repeat && activeItem.availableActions?.includes("editImage"))
          return;

        void actions.editItem(activeItem, "shortcutEdit");
        return;
      case "noteSelected":
        actions.openNote(activeItem, "shortcutNote");
        return;
      case "openMenu":
        closePreview("shortcutMenu");
        openItemMenu(activeItem);
        return;
      case "pasteAsMenu":
        // Images without recognized text and files have no other form: ⌥ / Alt+Enter pastes them
        // as Enter does, the arrows move on.
        if (
          selection.multiIds.length < 2 &&
          !activeItem.availableActions?.includes("pasteAs")
        ) {
          if (action.isArrow) {
            navigate(action.direction, false, false);
            return;
          }

          actions.paste(activeItem.id, false, "enterPaste");
          return;
        }

        closePreview("shortcutPasteAs");
        if (selection.multiIds.length > 1) {
          openPasteAsMenu(activeItem);
          return;
        }

        // A lone card left from a multi-selection is no multi-selection.
        selection.clearMultiSelection();
        void flip.open(activeItem, action.direction, flipSecretOf(activeItem));
        return;
    }
  };

  function flipSecretOf(item: ClipboardItem): FlipSecret {
    if (!item.isSensitive || !redactSecrets) return "none";

    return isSecretHeld(item.id) ? "shown" : "covered";
  }

  useKeyboardEvent("keydown", handleKeyDown);

  const handleKeyUp = (event: KeyboardEvent) => {
    if (event.key === "Shift") {
      setIsShiftPressed(false);

      return;
    }

    setIsModifierPressed(hasCommandModifier(event, isMac));
  };

  useKeyboardEvent("keyup", handleKeyUp);

  return { isModifierPressed, isShiftPressed, jumpTo, resetModifiers };
};

/** Where each arrow moves in the overview. */
const OVERVIEW_ARROWS: Partial<Record<string, OverviewMove>> = {
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
};

interface PendingJump {
  index: number;
  viewVersion: number | undefined;
  total: number;
}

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
