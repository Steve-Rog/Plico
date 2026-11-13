import { useEventListener, useMount } from "ahooks";
import { Empty, Spin } from "antd";
import type { TFunction } from "i18next";
import type {
  FC,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  type TopItemListProps,
  Virtuoso,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useSnapshot } from "valtio";
import {
  deleteClipboardItem,
  getClipboardItemText,
  hideWindow,
  listClipboardGroups,
  openClipboardItemLink,
  pasteClipboardItem,
  pasteClipboardItems,
  restoreDeletedClipboardItem,
  revealClipboardItem,
  saveClipboardImageToFile,
  toggleClipboardItemFavorite,
  toggleClipboardItemGroup,
  toggleClipboardItemPinned,
  writeToClipboard,
} from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { TAURI_EVENT } from "@/constants/events";
import { buildItemActionLabels } from "@/constants/itemActions";
import { typeFilterKind } from "@/constants/typeFilters";
import {
  parseWindowOpenGroupId,
  WINDOW_OPEN_SELECTION_ALL,
  WINDOW_OPEN_SELECTION_PRESERVE,
} from "@/constants/windowOpenSelection";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardItems } from "@/hooks/useClipboardItems";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardStatsState } from "@/stores/clipboardStats";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import type {
  ClipboardAction,
  ClipboardGroupRecord,
  ClipboardItem,
  ClipboardKind,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";
import type { ItemAction } from "@/types/settings";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { getMessageApi } from "@/utils/feedback";
import { isMac, isWin } from "@/utils/is";
import { prefersReducedMotion, SHELF_CARDS_ENTER_MS } from "@/utils/motion";
import {
  getSearchField,
  isCompositionKey,
  searchFieldHasSelection,
  searchFieldHasText,
} from "@/utils/typeToSearch";
import {
  CARD_DROPPED_EVENT,
  type CardDroppedDetail,
  type DragEndedPayload,
  type DropTarget,
  findDropTarget,
} from "../dropTarget";
import type { WindowVisibilityPayload } from "../hooks/previewController";
import {
  isSpaceKey,
  useClipboardPreviewController,
} from "../hooks/useClipboardPreviewController";
import ClipboardCard from "./cards/ClipboardCard";
import ShelfCard from "./cards/ShelfCard";
import NoteModal from "./NoteModal";
import TextEditModal, { type TextEditTarget } from "./TextEditModal";

/** Shortcut keys of the first 10 items: index 0-8 → 1-9, index 9 → 0 */
const KEY_HINTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

interface ClipboardUpdatedPayload {
  cleanup?: number;
  deduplicated?: boolean;
  id?: string;
  imported?: boolean;
  kind?: ClipboardKind;
  /** Set by Rust after an undo-delete; the list reloads and selects this id. */
  restored?: string;
}

interface ClipboardMenuActionPayload {
  action: ClipboardAction;
  groupId?: string;
  itemId: string;
}

/**
 * Clipboard history list: virtual scrolling + cards per type + paged loading of the visible range,
 * searching by the keyword (already debounced by Header).
 */
const List: FC = () => {
  const { t } = useTranslation("clipboard");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Multi-select (Ctrl/Cmd+click toggles, Shift+click selects a range), in selection order.
  const [multiIds, setMultiIds] = useState<string[]>([]);
  const [firstVisibleIndex, setFirstVisibleIndex] = useState(0);
  const [isModifierPressed, setIsModifierPressed] = useState(false);
  // Shift state: on Windows the shelf has no focus, so the keyboard hook reports it.
  const [isShiftPressed, setIsShiftPressed] = useState(false);
  const [customGroups, setCustomGroups] = useState<ClipboardGroupRecord[]>([]);
  const [noteTarget, setNoteTarget] = useState<ClipboardItem | null>(null);
  const [textEditTarget, setTextEditTarget] = useState<TextEditTarget | null>(
    null,
  );
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const isAtTopRef = useRef(true);
  const itemElementMapRef = useRef(new Map<string, HTMLDivElement>());
  const closePreviewRef = useRef<(reason: string) => void>(() => {});
  const displaySettingsMountedRef = useRef(false);
  const keywordRef = useRef("");
  const reloadCurrentRangeRef = useRef<() => void>(() => {});
  const deferredReloadRef = useRef(false);
  // The shelf starts hidden, so the initial value is false; the first `window://visibility` show
  // event flips it.
  // Clipboard updates arriving while dormant (hidden) are deferred: a hidden window is never
  // reloaded.
  const clipboardWindowVisibleRef = useRef(false);

  const snapshot = useSnapshot(clipboardViewState);
  const settings = useSnapshot(settingsState);
  const { appFilter, category, keyword, groupId, range } = snapshot;
  const autoPaste = settings.clipboard.content.autoPaste;
  const middleClick = settings.clipboard.content.middleClick;
  const display = settings.clipboard.display;
  // Paste-style shelf: horizontal card strip docked to the bottom of the screen.
  const isShelf = settings.clipboard.window.position === "bottom";
  const sort = settings.clipboard.content.sort;
  const redactSecrets = settings.clipboard.sensitive.redactSecrets;
  const quickActions = settings.clipboard.content.itemActions;
  const deleteFavoriteItems = settings.clipboard.content.deleteFavoriteItems;
  const deletePinnedItems = settings.clipboard.content.deletePinnedItems;
  const deleteFavoriteItemsOnlyInFavoriteGroup =
    settings.clipboard.content.deleteFavoriteItemsOnlyInFavoriteGroup;
  const { fileMaxCount } = display;
  const showOriginalPreview = settings.clipboard.content.showOriginalPreview;
  const quickActionLabels = buildItemActionLabels(t);
  const currentGroupName = getCurrentGroupName(customGroups, groupId);

  const {
    findItemById,
    getItem,
    getItemIndexById,
    loadRange,
    loadedInitial,
    loading,
    patchItemById,
    reload,
    reloadCurrentRange,
    removeItemById,
    total,
  } = useClipboardItems({
    favorite: range === "favorite" ? true : void 0,
    groupId: groupId ?? void 0,
    keyword: composeSearchKeyword(appFilter, keyword),
    sort,
    typeFilter: category ?? void 0,
  });
  const topItemCount = countLeadingPinnedItems(getItem);
  const {
    closeHoverPreviewForScroll,
    closePreview,
    handleItemPointerEnter,
    handleItemPointerLeave,
    handleItemPointerMove,
    handleKeyboardPreviewMove,
    handlePreviewAreaPointerLeave,
    handlePreviewSpaceDown,
    previewSession,
  } = useClipboardPreviewController({
    getActiveItem,
    itemElementMapRef,
    onHoverSelect: setSelectedId,
  });
  closePreviewRef.current = closePreview;
  reloadCurrentRangeRef.current = reloadCurrentRange;

  // Hand the total under the same filter, returned by Rust, to the footer (shared store), so the
  // footer needs no count IPC.
  useEffect(() => {
    if (loadedInitial) clipboardStatsState.total = total;
  }, [loadedInitial, total]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: snapshot is the trigger, not read inside
  useEffect(() => {
    setSelectedId(null);
    // Cards selected under the old filter may now be hidden: Enter must not paste them.
    clearMultiSelection();
    if (keywordRef.current !== keyword) keywordRef.current = keyword;
    deferredReloadRef.current = false;
    closePreview("filterChange");
  }, [snapshot]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: reload only on display settings that change the list payload; functions are read through refs
  useEffect(() => {
    if (!displaySettingsMountedRef.current) {
      displaySettingsMountedRef.current = true;
      return;
    }

    closePreviewRef.current("displaySettingChange");
    reloadCurrentRangeRef.current();
  }, [fileMaxCount, redactSecrets]);

  /**
   * Fetches the custom pinboards from Rust, for the empty state's pinboard name.
   */
  const loadGroups = async () => {
    const groups = await listClipboardGroups();

    setCustomGroups(groups);
  };

  /**
   * Fetches the pinboard names on first mount.
   */
  useMount(() => {
    void loadGroups();
  });

  /**
   * Refreshes the pinboard names for the empty state after pinboards change.
   */
  const handleGroupsUpdated = () => {
    void loadGroups();
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED, handleGroupsUpdated);

  /**
   * On a clipboard update: refresh only when the list is at the start; otherwise wait until the
   * user scrolls back to it,
   * so the current position is not disturbed.
   * The latest scroll position comes from a ref, so the closure never reads a stale value (the
   * subscription is set up once).
   */
  const handleClipboardUpdated = (payload: ClipboardUpdatedPayload) => {
    // While the shelf is hidden (frozen) do not reload: only mark pending, so frequent copies
    // while hidden cause no repeated IPC + renders.
    if (!clipboardWindowVisibleRef.current) {
      deferredReloadRef.current = true;
      return;
    }

    if (payload.cleanup !== void 0) {
      closePreview("cleanup");
      setSelectedId(null);
      deferredReloadRef.current = false;
      if (clipboardStatsState.total !== null) {
        clipboardStatsState.total = Math.max(
          clipboardStatsState.total - payload.cleanup,
          0,
        );
      }
      requestReloadAtTop();
      return;
    }

    if (payload.imported) {
      closePreview("backupImport");
      setSelectedId(null);
      requestReloadAtTop();
      return;
    }

    if (payload.restored) {
      closePreview("restore");
      setSelectedId(payload.restored);
      requestReloadAtTop();
      return;
    }

    if (payload.deduplicated) {
      if (
        !shouldRefreshCurrentGroup(
          clipboardViewState.range,
          clipboardViewState.category,
          clipboardViewState.groupId,
          payload.kind,
        )
      ) {
        return;
      }

      requestReloadAtTop();
      return;
    }

    if (
      !shouldRefreshCurrentGroup(
        clipboardViewState.range,
        clipboardViewState.category,
        clipboardViewState.groupId,
        payload.kind,
      )
    ) {
      return;
    }

    requestReloadAtTop();
  };

  useTauriListen<ClipboardUpdatedPayload>(
    TAURI_EVENT.CLIPBOARD_UPDATED,
    (event) => {
      handleClipboardUpdated(event.payload);
    },
  );

  /**
   * Shelf visibility change: updates the visibility mirror; on show resets the pinboard and
   * scroll position as configured.
   * The visibility ref lets `handleClipboardUpdated` know it is frozen: while hidden it only
   * marks pending, no reload.
   */
  const handleWindowVisibility = (event: {
    payload: WindowVisibilityPayload;
  }) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    clipboardWindowVisibleRef.current = visible;
    clearMultiSelection();
    setIsShiftPressed(false);
    // Ctrl+digit pastes and hides the shelf while Ctrl is still down: its keyup may never arrive.
    setIsModifierPressed(false);
    if (!visible) return;

    // The cards are still entering for a moment: place the selection ring once they have settled.
    window.setTimeout(() => {
      updateSelectionRingRef.current(true);
    }, RING_SETTLE_MS);

    const {
      scrollToTopOnOpen,
      selectCategoryOnOpen,
      selectGroupOnOpen,
      selectRangeOnOpen,
    } = settings.clipboard.window;
    const shouldResetSelection =
      selectRangeOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE ||
      selectCategoryOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE ||
      selectGroupOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE;
    if (!scrollToTopOnOpen && !shouldResetSelection) return;

    closePreview("windowOpenReset");

    if (selectRangeOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
      clipboardViewState.range = selectRangeOnOpen;
    }

    if (selectCategoryOnOpen === WINDOW_OPEN_SELECTION_ALL) {
      clipboardViewState.category = null;
    } else if (selectCategoryOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
      clipboardViewState.category = selectCategoryOnOpen;
    }

    const openGroupId = parseWindowOpenGroupId(selectGroupOnOpen);
    if (selectGroupOnOpen === WINDOW_OPEN_SELECTION_ALL) {
      clipboardViewState.groupId = null;
    } else if (openGroupId) {
      clipboardViewState.groupId = openGroupId;
    }

    if (!scrollToTopOnOpen) return;

    setSelectedId(null);
    virtuosoRef.current?.scrollToIndex({ behavior: "auto", index: 0 });
    consumeDeferredReloadAtTop();
  };

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    handleWindowVisibility,
  );

  /**
   * Delete / favorite / note commands do not broadcast clipboard://updated, so the local mirror
   * is changed in place,
   * without a page reload that would lose scroll and selection.
   */
  const removeItem = (id: string) => {
    removeItemById(id);
    setMultiIds((current) => {
      if (!current.includes(id)) return current;

      return current.filter((value) => {
        return value !== id;
      });
    });
  };

  const patchItem = (id: string, patch: Partial<ClipboardItem>) => {
    patchItemById(id, patch);
  };

  /**
   * After a favorite toggle: in the favorites view an unfavorited item leaves the list at once;
   * elsewhere only the flag changes.
   */
  const handleFavoriteToggled = (id: string, isFavorite: boolean) => {
    if (range === "favorite" && !isFavorite) {
      removeItem(id);
      return;
    }

    patchItem(id, { isFavorite });
  };

  /**
   * Syncs the local mirror after a note is saved; the backend may also favorite it (autoFavorite),
   * so that is copied too.
   */
  const handleNoteSaved = (
    id: string,
    note: string | null,
    autoFavorited: boolean,
  ) => {
    patchItem(id, autoFavorited ? { isFavorite: true, note } : { note });
  };

  const handleCloseNote = () => {
    setNoteTarget(null);
  };

  /**
   * Opens the item's note editor; if the item is being previewed, the preview closes first so
   * the windows do not cover each other.
   */
  const handleOpenNote = (item: ClipboardItem, reason: string) => {
    if (previewSession?.itemId === item.id) closePreview(reason);

    setNoteTarget(item);
  };

  /**
   * Opens the text editor for a text item, closing its preview first (the shortcut also works while
   * the preview is open). The full text is loaded from Rust; a refusal (masked sensitive item) was
   * already shown by `call`.
   */
  const handleOpenTextEdit = async (item: ClipboardItem, reason: string) => {
    if (!item.availableActions?.includes("editText")) return;
    if (previewSession) closePreview(reason);

    try {
      const text = await getClipboardItemText(item.id);
      setTextEditTarget({ item, text });
    } catch {
      // `call` already reported the reason.
    }
  };

  const handleCloseTextEdit = () => {
    setTextEditTarget(null);
  };

  const handleTextSaved = (updated: ClipboardItem) => {
    patchItem(updated.id, updated);
  };

  /**
   * Syncs the local mirror after the context menu moved an item to a pinboard; in a pinboard view
   * an item moved elsewhere is removed.
   */
  const handleMoveToGroup = async (
    item: ClipboardItem,
    targetGroupId: string,
    quiet = false,
  ) => {
    if (previewSession?.itemId === item.id) closePreview("moveToGroup");

    // Paste-style pinboards: the menu toggles membership; an item can be in several.
    const member = await toggleClipboardItemGroup(item.id, targetGroupId, {
      quiet,
    });

    if (!member && groupId === targetGroupId) {
      removeItem(item.id);
      return;
    }

    const nextIds = new Set(getItemGroupIds(item));
    if (member) nextIds.add(targetGroupId);
    else nextIds.delete(targetGroupId);

    patchItem(item.id, { groupIds: [...nextIds].join(",") || void 0 });
  };

  /**
   * A card was dropped on the shelf itself: on a pinboard tab it joins that pinboard, on Preferiti it
   * becomes a favorite. Dropping it where it already belongs only says so.
   */
  const handleCardDropped = async (payload: DragEndedPayload) => {
    if (!payload.inside) return;

    const target = findDropTarget(payload.x, payload.y);
    if (!target) return;

    await applyCardDrop(payload.itemId, target);
  };

  /**
   * Adds the dropped card to the pinboard or favorites it, with the confirmation message.
   */
  const applyCardDrop = async (itemId: string, target: DropTarget) => {
    const item = findItemById(itemId);
    if (!item) return;

    const message = getMessageApi();

    if (target.kind === "favorite") {
      if (item.isFavorite) {
        message.info(t("shelf.dropAlreadyFavorite"));

        return;
      }

      const next = await toggleClipboardItemFavorite(item.id, true, {
        quiet: true,
      });
      handleFavoriteToggled(item.id, next);
      message.success(t("shelf.dropFavorited"));

      return;
    }

    const name =
      customGroups.find((record) => {
        return record.id === target.groupId;
      })?.name ?? "";

    if (getItemGroupIds(item).includes(target.groupId)) {
      message.info(t("shelf.dropAlreadyInPinboard", { name }));

      return;
    }

    await handleMoveToGroup(item, target.groupId, true);
    message.success(t("shelf.dropAddedToPinboard", { name }));
  };

  // A link preview arrived: reload the visible cards so the link card picks it up.
  useTauriListen(TAURI_EVENT.LINK_PREVIEW_UPDATED, () => {
    reloadCurrentRangeRef.current();
  });

  // macOS: the drop position comes from Rust. On Windows the tabs report the drop themselves.
  useTauriListen<DragEndedPayload>(TAURI_EVENT.DRAG_OUT_ENDED, (event) => {
    if (isWin) return;

    void handleCardDropped(event.payload);
  });

  useEventListener(CARD_DROPPED_EVENT, (event: Event) => {
    const { detail } = event as CustomEvent<CardDroppedDetail>;

    void applyCardDrop(detail.itemId, detail.target);
  });

  /**
   * The selected item. Without an explicit selection, the first item of the visible range.
   */
  function getActiveItem() {
    if (total === 0) return null;

    if (selectedId === null) {
      return getItem(firstVisibleIndex) ?? getItem(0);
    }

    return findItemById(selectedId);
  }

  /**
   * Registers the DOM node of a virtual list item; the preview uses it to read the anchor rect.
   */
  const registerItemElement = (id: string) => {
    return (node: HTMLDivElement | null) => {
      if (node) {
        itemElementMapRef.current.set(id, node);
        return;
      }

      itemElementMapRef.current.delete(id);
    };
  };

  /**
   * Delete from a shortcut: reuses the confirmation built into `deleteClipboardItem`,
   * and syncs the local mirror only when the user confirmed and Rust deleted it.
   */
  const handleShortcutDelete = async (id: string) => {
    const target = findItemById(id);

    if (!target || !canDeleteItem(target)) return;

    if (previewSession?.itemId === id) closePreview("delete");

    const deleted = await deleteClipboardItem(
      id,
      target.isFavorite,
      target.isPinned,
    );

    if (!deleted) return;

    setSelectedId(
      getSelectedIdAfterDelete(
        getItem,
        getItemIndexById,
        firstVisibleIndex,
        selectedId,
        id,
      ),
    );
    removeItem(id);
  };

  /**
   * Favorite toggle from a shortcut: the next state comes from the item's isFavorite,
   * and with the real state from Rust it goes through `handleFavoriteToggled` (removed in the
   * favorites view when unfavorited).
   */
  const handleShortcutToggleFavorite = async (id: string) => {
    const current = findItemById(id);

    if (!current) return;

    const next = await toggleClipboardItemFavorite(id, !current.isFavorite);

    handleFavoriteToggled(id, next);
  };

  /**
   * Toggles pinned; pinning changes the order, so the current range is reloaded to keep trusting
   * the backend order.
   */
  const handleTogglePinned = async (id: string) => {
    const current = findItemById(id);

    if (!current) return;

    const next = await toggleClipboardItemPinned(id, !current.isPinned);

    patchItem(id, { isPinned: next });
    reloadCurrentRange();
  };

  /**
   * Runs "open" from the actions the backend declares for the item: link / email / reveal file
   * share Cmd/Ctrl+O.
   */
  const handleShortcutOpen = async (
    item: ClipboardItem,
    action: ClipboardAction,
  ) => {
    if (previewSession?.itemId === item.id) closePreview("shortcutOpen");

    switch (action) {
      case "openLink":
        await openClipboardItemLink(item.id, false);
        return;
      case "sendEmail":
        await openClipboardItemLink(item.id, true);
        return;
      case "revealInFinder":
      case "revealInExplorer":
        await revealClipboardItem(item.id);
        return;
      default:
        return;
    }
  };

  /**
   * Rust context-menu click event: carries `{action, itemId}`.
   * A ref always points at the current render's dispatcher, because `useTauriListen` captures
   * the closure only once on mount
   * and would see stale state (same approach as `handleClipboardUpdated`).
   */
  const handleMenuActionRef = useRef<
    (payload: ClipboardMenuActionPayload) => void
  >(() => {});
  handleMenuActionRef.current = (payload) => {
    const { action, groupId: targetGroupId, itemId } = payload;
    const target = findItemById(itemId);

    if (!target) return;

    switch (action) {
      case "paste":
        closePreview("paste");
        pasteClipboardItem(target.id, false);
        return;
      case "pasteAsPlainText":
      case "pasteAsPath":
        closePreview("pastePlain");
        pasteClipboardItem(target.id, true);
        return;
      case "copy":
        if (previewSession?.itemId === target.id) closePreview("copy");
        writeToClipboard(target.id, false);
        return;
      case "saveImage":
        if (previewSession?.itemId === target.id) closePreview("saveImage");
        saveClipboardImageToFile(target.id);
        return;
      case "openLink":
        if (previewSession?.itemId === target.id) closePreview("openLink");
        openClipboardItemLink(target.id, false);
        return;
      case "sendEmail":
        if (previewSession?.itemId === target.id) closePreview("sendEmail");
        openClipboardItemLink(target.id, true);
        return;
      case "revealInFinder":
      case "revealInExplorer":
        if (previewSession?.itemId === target.id) closePreview("reveal");
        revealClipboardItem(target.id);
        return;
      case "toggleFavorite":
        handleShortcutToggleFavorite(target.id);
        return;
      case "togglePinned":
        handleTogglePinned(target.id);
        return;
      case "moveToGroup":
        if (!targetGroupId) return;

        void handleMoveToGroup(target, targetGroupId);
        return;
      case "editText":
        void handleOpenTextEdit(target, "editText");
        return;
      case "editNote":
        handleOpenNote(target, "editNote");
        return;
      case "delete":
        if (!canDeleteItem(target)) return;

        handleShortcutDelete(target.id);
        return;
    }
  };

  const handleMenuActionEvent = (event: { payload: unknown }) => {
    handleMenuActionRef.current(event.payload as ClipboardMenuActionPayload);
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_MENU_ACTION, handleMenuActionEvent);

  const handleKeyDown = (event: KeyboardEvent) => {
    // Keys of an IME / dead-key composition belong to the search box (Enter commits, arrows pick).
    if (isCompositionKey(event)) return;

    if (event.key === "Shift") {
      setIsShiftPressed(true);

      return;
    }

    // An open editor owns the keyboard: Enter must not paste, Esc must not hide the shelf.
    if (noteTarget || textEditTarget) return;

    const eventModifierPressed = isMac ? event.metaKey : event.ctrlKey;

    setIsModifierPressed(eventModifierPressed);

    if (event.key === "Escape") {
      event.preventDefault();
      closeTopEscapeLayer();

      return;
    }

    // ⌘Z / Ctrl+Z: undo the last delete (works even when the list is now empty). Inside a text field it
    // stays the native text undo, so a deleted item is never resurrected by accident.
    if (eventModifierPressed && event.key.toLowerCase() === "z") {
      const target = event.target;
      const searchField = getSearchField(target);
      const isTextField =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLElement && target.isContentEditable);

      // The empty search box is focused only for type-to-search: ⌘Z there still undoes a delete.
      if (isTextField && (!searchField || searchFieldHasText(searchField)))
        return;

      event.preventDefault();
      void restoreDeletedClipboardItem();

      return;
    }

    if (total === 0) return;

    if (event.key === "Enter") {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (multiIds.length > 0) {
        pasteMultiSelection(eventModifierPressed || event.shiftKey);

        return;
      }

      if (!activeItem) return;

      closePreview("enterPaste");
      // Paste-style: Shift+Enter (or Ctrl+Enter) pastes as plain text.
      pasteClipboardItem(activeItem.id, eventModifierPressed || event.shiftKey);

      return;
    }

    // While searching, Space types into the query (type-to-search) instead of previewing.
    const searchField = getSearchField(event.target);
    const isTypingQuery =
      keyword.length > 0 || (searchField && searchFieldHasText(searchField));

    if (isSpaceKey(event) && !isTypingQuery) {
      handlePreviewSpaceDown(event);
      return;
    }

    if (
      eventModifierPressed &&
      (event.key === "Backspace" || event.key === "Delete")
    ) {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      handleShortcutDelete(activeItem.id);

      return;
    }

    if (
      eventModifierPressed &&
      event.key.toLowerCase() === "c" &&
      !shouldUseNativeCopy(event)
    ) {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      if (previewSession?.itemId === activeItem.id)
        closePreview("shortcutCopy");

      writeToClipboard(activeItem.id, false);

      return;
    }

    if (eventModifierPressed && event.key.toLowerCase() === "o") {
      const activeItem = getActiveItem();

      if (!activeItem) return;

      const openAction = getOpenClipboardAction(activeItem.availableActions);

      if (!openAction) return;

      event.preventDefault();
      void handleShortcutOpen(activeItem, openAction);

      return;
    }

    if (eventModifierPressed && event.key.toLowerCase() === "d") {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      handleShortcutToggleFavorite(activeItem.id);

      return;
    }

    if (eventModifierPressed && event.key.toLowerCase() === "t") {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      handleTogglePinned(activeItem.id);

      return;
    }

    if (eventModifierPressed && event.key.toLowerCase() === "e") {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      void handleOpenTextEdit(activeItem, "shortcutEditText");

      return;
    }

    if (eventModifierPressed && event.key.toLowerCase() === "m") {
      event.preventDefault();

      const activeItem = getActiveItem();

      if (!activeItem) return;

      handleOpenNote(activeItem, "shortcutNote");

      return;
    }

    // In the shelf, Left/Right move between cards (mapped onto the list's Up/Down logic).
    const navEvent =
      isShelf && (event.key === "ArrowLeft" || event.key === "ArrowRight")
        ? new KeyboardEvent("keydown", {
            key: event.key === "ArrowLeft" ? "ArrowUp" : "ArrowDown",
          })
        : event;

    if (navEvent.key !== "ArrowUp" && navEvent.key !== "ArrowDown") return;

    event.preventDefault();

    const next = getNextKeyboardTarget(navEvent);

    if (!next) return;

    // Shift+arrow extends the multi-selection from the card that was highlighted.
    // A plain arrow goes back to a single selection, as in Paste.
    if (isShelf && (event.shiftKey || isShiftPressed)) {
      extendMultiSelection(getActiveItem()?.id ?? null, next.item.id);
    } else {
      clearMultiSelection();
    }

    setSelectedId(next.item.id);
    virtuosoRef.current?.scrollIntoView({
      behavior: "smooth",
      index: next.index,
    });

    handleKeyboardPreviewMove(next.item);
  };

  useKeyboardEvent("keydown", handleKeyDown);

  const handleKeyUp = (event: KeyboardEvent) => {
    if (event.key === "Shift") {
      setIsShiftPressed(false);

      return;
    }

    const eventModifierPressed = isMac ? event.metaKey : event.ctrlKey;

    setIsModifierPressed(eventModifierPressed);
  };

  useKeyboardEvent("keyup", handleKeyUp);

  const handleRangeChanged = ({
    endIndex,
    startIndex,
  }: {
    startIndex: number;
    endIndex: number;
  }) => {
    setFirstVisibleIndex(startIndex);

    closeHoverPreviewForScroll();
    loadRange(startIndex, endIndex);
  };

  const handleAtTopStateChange = (atTop: boolean) => {
    isAtTopRef.current = atTop;

    if (!atTop) return;

    consumeDeferredReloadAtTop();
  };

  /**
   * Auto-refresh requests run only at the start of the list; elsewhere they stay pending until
   * the user is back there.
   */
  function requestReloadAtTop() {
    if (!isAtTopRef.current) {
      deferredReloadRef.current = true;
      return;
    }

    deferredReloadRef.current = false;
    reload();
  }

  /**
   * Consumes a pending refresh; after the scroll-to-start preference or when the user scrolls
   * back by hand.
   */
  function consumeDeferredReloadAtTop() {
    if (!deferredReloadRef.current) return;

    requestReloadAtTop();
  }

  const rootRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLDivElement>(null);

  /**
   * The highlighted card is marked by one ring that slides from card to card (iOS-style) instead of
   * an outline on each card. It is positioned from the card's on-screen box.
   */
  const updateSelectionRing = (animate: boolean) => {
    const ring = ringRef.current;
    const root = rootRef.current;
    if (!ring || !root) return;

    const activeId = getActiveItem()?.id;
    const card = activeId ? itemElementMapRef.current.get(activeId) : void 0;
    if (!card) {
      ring.style.opacity = "0";

      return;
    }

    const cardBox = card.getBoundingClientRect();
    const rootBox = root.getBoundingClientRect();

    ring.style.transition =
      animate && !prefersReducedMotion() ? RING_TRANSITION : "none";
    ring.style.opacity = "1";
    ring.style.width = `${cardBox.width + 2 * RING_INFLATE}px`;
    ring.style.height = `${cardBox.height + 2 * RING_INFLATE}px`;
    ring.style.transform = `translate(${cardBox.left - rootBox.left - RING_INFLATE}px, ${cardBox.top - rootBox.top - RING_INFLATE}px)`;
  };
  const updateSelectionRingRef = useRef(updateSelectionRing);
  updateSelectionRingRef.current = updateSelectionRing;

  // biome-ignore lint/correctness/useExhaustiveDependencies: these values are what moves the ring
  useEffect(() => {
    if (!isShelf) return;

    const frame = requestAnimationFrame(() => {
      updateSelectionRingRef.current(true);
    });

    return () => {
      cancelAnimationFrame(frame);
    };
  }, [isShelf, selectedId, firstVisibleIndex, total, loadedInitial]);

  // Scrolling, a resize, or cards moving in the list (pin / unpin, new items) shift the cards under
  // the ring: follow them, at most once a frame and without sliding.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the list root only exists once loaded
  useEffect(() => {
    const root = rootRef.current;
    if (!isShelf || !root) return;

    let frame = 0;
    const scheduleRingUpdate = () => {
      if (frame !== 0) return;

      frame = requestAnimationFrame(() => {
        frame = 0;
        updateSelectionRingRef.current(false);
      });
    };

    root.addEventListener("scroll", scheduleRingUpdate, true);
    const resizeObserver = new ResizeObserver(scheduleRingUpdate);
    resizeObserver.observe(root);
    const mutationObserver = new MutationObserver(scheduleRingUpdate);
    mutationObserver.observe(root, { childList: true, subtree: true });

    return () => {
      cancelAnimationFrame(frame);
      root.removeEventListener("scroll", scheduleRingUpdate, true);
      resizeObserver.disconnect();
      mutationObserver.disconnect();
    };
  }, [isShelf, loadedInitial, total]);

  if (loading && !loadedInitial) {
    return (
      <div className="flex flex-1 items-center justify-center">
        <Spin />
      </div>
    );
  }

  if (loadedInitial && total === 0) {
    const description = getEmptyDescription(
      t,
      keyword,
      range,
      category,
      groupId,
      currentGroupName,
    );

    return (
      <div
        className="flex flex-1 flex-col items-center justify-center"
        data-tauri-drag-region
      >
        <Empty description={description} image={Empty.PRESENTED_IMAGE_SIMPLE} />
      </div>
    );
  }

  return (
    <div
      className="relative flex-1 overflow-hidden"
      onPointerLeave={handlePreviewAreaPointerLeave}
      ref={rootRef}
      role="listbox"
    >
      <VirtuosoScroller hideScrollbar={isShelf} wheelToHorizontal={isShelf}>
        {renderVirtuoso}
      </VirtuosoScroller>

      {isShelf && <div aria-hidden className="shelf-ring" ref={ringRef} />}

      {multiIds.length > 0 && (
        <div className="pointer-events-none absolute right-5 bottom-1 z-10 rounded-full bg-ant-primary px-3 py-0.5 text-ant-bg-base text-xs shadow-md">
          {t("shelf.multiSelected", { count: multiIds.length })}
        </div>
      )}

      <NoteModal
        item={noteTarget}
        onClose={handleCloseNote}
        onSaved={handleNoteSaved}
      />

      <TextEditModal
        onClose={handleCloseTextEdit}
        onSaved={handleTextSaved}
        target={textEditTarget}
      />
    </div>
  );

  function renderVirtuoso(props: VirtuosoScrollerChildrenProps) {
    const { scrollerRef } = props;

    return (
      <Virtuoso
        atTopStateChange={handleAtTopStateChange}
        components={isShelf ? SHELF_COMPONENTS : LIST_COMPONENTS}
        computeItemKey={computeItemKey}
        horizontalDirection={isShelf}
        itemContent={renderItemContent}
        rangeChanged={handleRangeChanged}
        ref={virtuosoRef}
        scrollerRef={scrollerRef}
        topItemCount={isShelf ? 0 : topItemCount}
        totalCount={total}
      />
    );
  }

  function renderItemContent(index: number) {
    const item = getItem(index);
    if (!item) return renderPlaceholderItem(index);

    const handlePointerEnter = (event: ReactPointerEvent<HTMLDivElement>) => {
      handleItemPointerEnter(item, event);
    };

    const handlePointerLeave = () => {
      handleItemPointerLeave();
    };

    const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
      handleItemPointerMove(item, event);
    };

    const relativeIndex = index - firstVisibleIndex;
    const hintKey =
      relativeIndex >= 0 && relativeIndex < 10
        ? KEY_HINTS[relativeIndex]
        : void 0;

    const handleQuickPaste = () => {
      closePreview("quickPaste");
      pasteClipboardItem(item.id, false);
    };

    const handleOpenLink = () => {
      closePreview("openLink");
      openClipboardItemLink(item.id, item.subKind === "email");
    };

    const handleEditNote = () => {
      handleOpenNote(item, "editNote");
    };

    const handleQuickAction = async (action: ItemAction) => {
      if (action === "delete" && !canDeleteItem(item)) return;

      switch (action) {
        case "paste":
          closePreview("quickPaste");
          await pasteClipboardItem(item.id, false);
          return;
        case "pastePlain":
          closePreview("quickPastePlain");
          await pasteClipboardItem(item.id, true);
          return;
        case "pastePath":
          closePreview("quickPastePath");
          await pasteClipboardItem(item.id, true);
          return;
        case "copy":
          if (previewSession?.itemId === item.id) closePreview("quickCopy");
          await writeToClipboard(item.id, false);
          return;
        case "copyPlain":
          if (previewSession?.itemId === item.id) {
            closePreview("quickCopyPlain");
          }
          await writeToClipboard(item.id, true);
          return;
        case "openLink":
          if (previewSession?.itemId === item.id) {
            closePreview("quickOpenLink");
          }
          await openClipboardItemLink(item.id, false);
          return;
        case "sendEmail":
          if (previewSession?.itemId === item.id) {
            closePreview("quickSendEmail");
          }
          await openClipboardItemLink(item.id, true);
          return;
        case "reveal":
          if (previewSession?.itemId === item.id) closePreview("quickReveal");
          await revealClipboardItem(item.id);
          return;
        case "note":
          handleEditNote();
          return;
        case "pinItem":
          await handleTogglePinned(item.id);
          return;
        case "star":
          await handleShortcutToggleFavorite(item.id);
          return;
        case "delete":
          await handleShortcutDelete(item.id);
          return;
      }
    };

    const handleMouseDown = (event: ReactMouseEvent<HTMLDivElement>) => {
      // The shelf is not focusable on Windows, so the mouse event carries no modifiers: also use the
      // Ctrl/Shift state reported by the keyboard hook.
      const modifier = isMac
        ? event.metaKey
        : event.ctrlKey || isModifierPressed;
      const shift = event.shiftKey || isShiftPressed;
      if (event.button === 0 && (modifier || shift)) {
        event.preventDefault();
        closePreview("multiSelect");

        if (shift) {
          selectRangeTo(index, item.id);
        } else {
          toggleMultiSelected(item.id);
        }

        return;
      }

      if (event.button !== 0) {
        if (event.button !== 1) return;

        event.preventDefault();

        if (middleClick === "singleClickPaste") {
          setSelectedId(item.id);
          closePreview("middleClickPaste");
          pasteClipboardItem(item.id, false);
          return;
        }

        if (middleClick === "singleClickPastePlain") {
          setSelectedId(item.id);
          closePreview("middleClickPastePlain");
          pasteClipboardItem(item.id, true);
          return;
        }

        if (middleClick === "singleClickCopy") {
          setSelectedId(item.id);
          closePreview("middleClickCopy");
          writeToClipboard(item.id, false);
          return;
        }

        if (middleClick === "singleClickCopyPlain") {
          setSelectedId(item.id);
          closePreview("middleClickCopyPlain");
          writeToClipboard(item.id, true);
        }

        return;
      }

      // A plain click goes back to a single selection, as in Paste.
      clearMultiSelection();
      setSelectedId(item.id);

      if (autoPaste === "singleClickPaste") {
        closePreview("singleClickPaste");
        pasteClipboardItem(item.id, false);
        return;
      }

      if (autoPaste === "singleClickCopy") {
        closePreview("singleClickCopy");
        writeToClipboard(item.id, false);
      }
    };

    const handleAuxClick = (event: ReactMouseEvent<HTMLDivElement>) => {
      if (event.button !== 1) return;

      event.preventDefault();
    };

    const handleDoubleClick = () => {
      if (autoPaste === "doubleClickPaste") {
        closePreview("doubleClickPaste");
        pasteClipboardItem(item.id, false);
        return;
      }

      if (autoPaste === "doubleClickCopy") {
        closePreview("doubleClickCopy");
        writeToClipboard(item.id, false);
      }
    };

    const availableActions = getAllowedClipboardActions(
      item.availableActions,
      item,
      canDeleteItem,
    );
    const visibleQuickActions = getAllowedItemActions(
      quickActions,
      item,
      canDeleteItem,
    );

    const isItemSelected =
      selectedId === null
        ? index === firstVisibleIndex
        : item.id === selectedId;

    if (isShelf) {
      return (
        // Square cards: the width matches the height the 340 px shelf leaves for a card
        // (`SHELF_HEIGHT_LOGICAL` in Rust). A fixed width keeps the virtual list's measurements stable.
        <div className={cn("h-full w-75 py-3 pr-4", { "pl-5": index === 0 })}>
          <ShelfCard
            availableActions={availableActions}
            enterOrder={index - firstVisibleIndex}
            hintKey={hintKey}
            isMultiSelected={multiIds.includes(item.id)}
            isSelected={isItemSelected}
            item={item}
            onAuxClick={handleAuxClick}
            onDoubleClick={handleDoubleClick}
            onMouseDown={handleMouseDown}
            onPointerEnter={handlePointerEnter}
            onPointerLeave={handlePointerLeave}
            onPointerMove={handlePointerMove}
            onQuickPaste={hintKey ? handleQuickPaste : void 0}
            pinboards={getItemPinboards(item, customGroups)}
            rootRef={registerItemElement(item.id)}
          />
        </div>
      );
    }

    return (
      <div className={cn("px-3", { "pt-3": index !== 0 })}>
        <ClipboardCard
          availableActions={availableActions}
          hintKey={hintKey}
          isLinkActive={isModifierPressed}
          isSelected={
            selectedId === null
              ? index === firstVisibleIndex
              : item.id === selectedId
          }
          item={item}
          onAuxClick={handleAuxClick}
          onDoubleClick={handleDoubleClick}
          onMouseDown={handleMouseDown}
          onOpenLink={handleOpenLink}
          onPointerEnter={handlePointerEnter}
          onPointerLeave={handlePointerLeave}
          onPointerMove={handlePointerMove}
          onQuickAction={handleQuickAction}
          onQuickPaste={hintKey ? handleQuickPaste : void 0}
          quickActionLabels={quickActionLabels}
          quickActions={visibleQuickActions}
          rootRef={registerItemElement(item.id)}
          showOriginalOnHover={showOriginalPreview}
        />
      </div>
    );
  }

  function renderPlaceholderItem(index: number) {
    if (isShelf) {
      return (
        <div
          aria-hidden="true"
          className={cn("h-full w-75 py-3 pr-4", { "pl-5": index === 0 })}
        >
          <div className="size-full rounded-4 bg-ant-fill-quaternary" />
        </div>
      );
    }

    return (
      <div aria-hidden="true" className={cn("px-3", { "pt-3": index !== 0 })}>
        <div className="min-h-24 rounded-2 border border-ant-border-secondary bg-ant-fill-quaternary p-2">
          <div className="flex items-center gap-1 text-ant-secondary text-xs">
            <span className="size-4 rounded-1 bg-ant-fill-secondary" />
            <span className="h-3 w-16 rounded-1 bg-ant-fill-secondary" />
          </div>
          <div className="mt-3 flex flex-col gap-2">
            <span className="h-3 w-9/12 rounded-1 bg-ant-fill-secondary" />
            <span className="h-3 w-6/12 rounded-1 bg-ant-fill-secondary" />
          </div>
        </div>
      </div>
    );
  }

  /**
   * The next item for an arrow key.
   */
  function getNextKeyboardTarget(event: KeyboardEvent) {
    const nextIndex = getNextKeyboardIndex(
      getItemIndexById,
      firstVisibleIndex,
      selectedId,
      total,
      event.key,
    );
    const item = getItem(nextIndex);
    if (!item) {
      loadRange(nextIndex, nextIndex);
      return null;
    }

    return { index: nextIndex, item };
  }

  /**
   * Whether the item may be deleted: favorites / pinned items follow their own protection switch.
   */
  function canDeleteItem(item: ClipboardItem) {
    if (item.isPinned && !deletePinnedItems) return false;

    if (!item.isFavorite) return true;

    if (!deleteFavoriteItems) return false;

    if (!deleteFavoriteItemsOnlyInFavoriteGroup) return true;

    return range === "favorite";
  }

  /**
   * Adds the item to the multi-selection, or removes it when already selected. The first toggle
   * also takes in the currently highlighted card so Ctrl+click extends that selection.
   */
  function toggleMultiSelected(id: string) {
    setMultiIds((current) => {
      if (current.includes(id)) {
        return current.filter((value) => {
          return value !== id;
        });
      }

      const anchor = current.length === 0 ? selectedId : null;
      if (anchor !== null && anchor !== id) return [anchor, id];

      return [...current, id];
    });
  }

  /**
   * Shift+arrow: starts (or grows) the multi-selection with the highlighted card and the one moved
   * to; moving back over the last added card shrinks it.
   */
  function extendMultiSelection(fromId: string | null, toId: string) {
    setMultiIds((current) => {
      const base = current.length > 0 || fromId === null ? current : [fromId];

      if (base.length >= 2 && base[base.length - 2] === toId) {
        return base.slice(0, -1);
      }

      return base.includes(toId) ? base : [...base, toId];
    });
  }

  /**
   * Shift+click: selects every loaded card between the highlighted one and `index`.
   */
  function selectRangeTo(index: number, id: string) {
    const anchorIndex =
      selectedId === null ? firstVisibleIndex : getItemIndexById(selectedId);
    if (anchorIndex === null || anchorIndex === void 0) {
      setMultiIds([id]);
      return;
    }

    const from = Math.min(anchorIndex, index);
    const to = Math.max(anchorIndex, index);
    const ids: string[] = [];
    for (let position = from; position <= to; position++) {
      const rangeItem = getItem(position);
      if (rangeItem) ids.push(rangeItem.id);
    }

    setMultiIds(anchorIndex <= index ? ids : ids.reverse());
  }

  /**
   * Drops the multi-selection; skips the state update (and the render) when it is already empty.
   */
  function clearMultiSelection() {
    setMultiIds((current) => {
      return current.length === 0 ? current : [];
    });
  }

  /**
   * Enter with a multi-selection: paste all selected cards, then clear the selection.
   */
  function pasteMultiSelection(plain: boolean) {
    const ids = multiIds;

    setMultiIds([]);
    closePreview("multiPaste");
    void pasteClipboardItems(ids, plain);
  }

  /**
   * ESC closes one layer at a time: preview, then pinboard, then category, then the window.
   */
  function closeTopEscapeLayer() {
    if (previewSession !== null) {
      closePreview("escape");
      return;
    }

    if (multiIds.length > 0) {
      setMultiIds([]);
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

    void hideWindow(WINDOW_LABEL.CLIPBOARD);
  }
};

/**
 * Builds the empty-list text from the search keyword, range, category and custom pinboard.
 */
function getEmptyDescription(
  t: TFunction<"clipboard">,
  keyword: string,
  range: ClipboardRange,
  category: ClipboardTypeFilter | null,
  groupId: string | null,
  groupName: string | null,
) {
  const isSearching = keyword.length > 0;
  const isFavorite = range === "favorite";
  const hasGroup = groupId !== null;
  const categoryLabel = category ? t(`empty.categories.${category}`) : "";
  const groupLabel = groupName ?? t("empty.groupFallback");

  if (isSearching) {
    return getSearchingEmptyDescription(
      t,
      keyword,
      isFavorite,
      hasGroup,
      groupLabel,
      categoryLabel,
    );
  }

  if (hasGroup) {
    if (isFavorite && category) {
      return t("empty.groupFavoriteCategory", {
        category: categoryLabel,
        group: groupLabel,
      });
    }

    if (isFavorite) {
      return t("empty.groupFavorites", { group: groupLabel });
    }

    if (category) {
      return t("empty.groupCategory", {
        category: categoryLabel,
        group: groupLabel,
      });
    }

    return t("empty.group", { group: groupLabel });
  }

  if (isFavorite && category) {
    return t("empty.favoriteCategory", { category: categoryLabel });
  }

  if (category) {
    return t("empty.category", { category: categoryLabel });
  }

  return t(isFavorite ? "empty.favorites" : "empty.history");
}

/**
 * Builds the empty-search text, covering the range / category / pinboard filters.
 */
function getSearchingEmptyDescription(
  t: TFunction<"clipboard">,
  keyword: string,
  isFavorite: boolean,
  hasGroup: boolean,
  groupLabel: string,
  categoryLabel: string,
) {
  const hasCategory = categoryLabel.length > 0;

  if (hasGroup) {
    if (isFavorite && hasCategory) {
      return t("empty.searchGroupFavoriteCategory", {
        category: categoryLabel,
        group: groupLabel,
        keyword,
      });
    }

    if (isFavorite) {
      return t("empty.searchGroupFavorites", {
        group: groupLabel,
        keyword,
      });
    }

    if (hasCategory) {
      return t("empty.searchGroupCategory", {
        category: categoryLabel,
        group: groupLabel,
        keyword,
      });
    }

    return t("empty.searchGroup", { group: groupLabel, keyword });
  }

  if (isFavorite && hasCategory) {
    return t("empty.searchFavoriteCategory", {
      category: categoryLabel,
      keyword,
    });
  }

  if (isFavorite) {
    return t("empty.searchFavorites", { keyword });
  }

  if (hasCategory) {
    return t("empty.searchCategory", { category: categoryLabel, keyword });
  }

  return t("empty.searchHistory", { keyword });
}

/**
 * The selected pinboard's name from the loaded pinboards; when missing the text layer falls
 * back.
 */
function getCurrentGroupName(
  groups: ClipboardGroupRecord[],
  groupId: string | null,
) {
  if (!groupId) return null;

  const current = groups.find((record) => {
    return record.id === groupId;
  });

  return current?.name ?? null;
}

/**
 * The next item index from the arrow key and the selected id.
 */
function getNextKeyboardIndex(
  getItemIndexById: (id: string) => number | null,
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
 * Pinboards (custom groups) the item belongs to, in pinboard order, for the card dots.
 */
function getItemPinboards(item: ClipboardItem, groups: ClipboardGroupRecord[]) {
  const ids = new Set(getItemGroupIds(item));

  return groups.filter((group) => {
    return ids.has(group.id);
  });
}

/**
 * Filters the context-menu actions by the protection rules, so protected items show no delete.
 */
function getAllowedClipboardActions(
  actions: ClipboardAction[] | undefined,
  item: ClipboardItem,
  canDeleteItem: (item: ClipboardItem) => boolean,
) {
  if (canDeleteItem(item)) return actions;

  return actions?.filter((action) => {
    return action !== "delete";
  });
}

/**
 * Takes the "open" action Cmd/Ctrl+O can run from the context actions the backend declared.
 */
function getOpenClipboardAction(actions: ClipboardAction[] | undefined) {
  const openActions: ClipboardAction[] = [
    "openLink",
    "sendEmail",
    "revealInFinder",
    "revealInExplorer",
  ];

  return actions?.find((action) => {
    return openActions.includes(action);
  });
}

/**
 * Filters the hover quick actions by the protection rules, so protected items show no delete
 * button.
 */
function getAllowedItemActions(
  actions: readonly ItemAction[],
  item: ClipboardItem,
  canDeleteItem: (item: ClipboardItem) => boolean,
) {
  if (canDeleteItem(item)) return [...actions];

  return actions.filter((action) => {
    return action !== "delete";
  });
}

/**
 * After deleting the active item, select the next one; at the end, the previous one.
 * A context-menu delete of a non-active item keeps the current selection, no unexpected jump.
 */
function getSelectedIdAfterDelete(
  getItem: (index: number) => ClipboardItem | null,
  getItemIndexById: (id: string) => number | null,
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
 * Whether Cmd/Ctrl+C should be left to the browser's own copy (inputs or a text selection).
 */
function shouldUseNativeCopy(event: KeyboardEvent) {
  const target = event.target;
  const searchField = getSearchField(target);
  if (searchField) return searchFieldHasSelection(searchField);

  if (target instanceof HTMLElement) {
    const tagName = target.tagName.toLowerCase();
    if (target.isContentEditable) return true;
    if (tagName === "input" || tagName === "textarea") return true;
  }

  const selection = window.getSelection();

  return Boolean(selection && !selection.isCollapsed);
}

const computeItemKey = (index: number, item?: ClipboardItem) => {
  return item?.id ?? `placeholder-${index}`;
};

/**
 * Virtuoso's pinned (sticky) items cover the scrolling content; a solid background stops items
 * below from showing through.
 */
const TopItemList: FC<TopItemListProps> = (props) => {
  const { children, style } = props;

  return (
    <div className="relative z-10 bg-ant-container" style={style}>
      {children}
    </div>
  );
};

/** Distance from the card edge to the outer edge of the selection ring (gap + ring width), px. */
const RING_INFLATE = 5;
/** A bit longer than the card entrance, before the ring is placed. */
const RING_SETTLE_MS = SHELF_CARDS_ENTER_MS + 40;
const RING_EASING = "cubic-bezier(0.2, 0.9, 0.25, 1)";
const RING_TRANSITION = `transform 240ms ${RING_EASING}, width 240ms ${RING_EASING}, height 240ms ${RING_EASING}, opacity 160ms ease-out`;

// Stable references: Virtuoso reads `components` on every render and must never get `undefined`.
const LIST_COMPONENTS = { TopItemList };
const SHELF_COMPONENTS = {};

/**
 * Counts the pinned items in a row at the start of the loaded page, for Virtuoso's sticky top
 * items.
 */
function countLeadingPinnedItems(
  getItem: (index: number) => ClipboardItem | null,
) {
  let count = 0;

  while (true) {
    const item = getItem(count);
    if (!item?.isPinned) break;

    count += 1;
  }

  return count;
}

/**
 * Whether an ordinary clipboard update would appear in the current pinboard list.
 */
function shouldRefreshCurrentGroup(
  range: ClipboardRange,
  category: ClipboardTypeFilter | null,
  groupId: string | null,
  kind?: ClipboardKind,
) {
  if (groupId) return false;
  if (range === "favorite") return false;
  if (!category) return true;
  if (kind === void 0) return false;

  // Link / color chips cannot tell from `kind` alone; a reload of a text item is cheap.
  return typeFilterKind(category) === kind;
}

/**
 * Query keyword sent to Rust: the app chip becomes an `app:"name"` token in front of the typed text,
 * which `split_app_filters` already understands.
 */
function composeSearchKeyword(appFilter: string | null, keyword: string) {
  if (!appFilter) return keyword;

  const token = `app:"${appFilter.split('"').join("")}"`;

  return keyword ? `${token} ${keyword}` : token;
}

export default List;
