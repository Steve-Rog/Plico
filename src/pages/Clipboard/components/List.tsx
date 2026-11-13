import { useEventListener } from "ahooks";
import { Empty, Spin } from "antd";
import type {
  FC,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import {
  type TopItemListProps,
  Virtuoso,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useSnapshot } from "valtio";
import { toggleClipboardItemFavorite } from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { TAURI_EVENT } from "@/constants/events";
import { buildItemActionLabels } from "@/constants/itemActions";
import {
  parseWindowOpenGroupId,
  WINDOW_OPEN_SELECTION_ALL,
  WINDOW_OPEN_SELECTION_PRESERVE,
} from "@/constants/windowOpenSelection";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { useClipboardItems } from "@/hooks/useClipboardItems";
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardStatsState } from "@/stores/clipboardStats";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem, ClipboardKind } from "@/types/clipboard";
import type { ItemAction } from "@/types/settings";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { getMessageApi } from "@/utils/feedback";
import { isMac, isWin } from "@/utils/is";
import { prefersReducedMotion, SHELF_CARDS_ENTER_MS } from "@/utils/motion";
import {
  CARD_DROPPED_EVENT,
  type CardDroppedDetail,
  type DragEndedPayload,
  type DropTarget,
  findDropTarget,
} from "../dropTarget";
import type { WindowVisibilityPayload } from "../hooks/previewController";
import { useClipboardPreviewController } from "../hooks/useClipboardPreviewController";
import { useItemActions } from "../hooks/useItemActions";
import { useShelfKeyboard } from "../hooks/useShelfKeyboard";
import { useShelfSelection } from "../hooks/useShelfSelection";
import {
  getCurrentGroupName,
  getEmptyDescription,
} from "../lib/emptyDescription";
import {
  canDeleteItem as canDeleteItemByRules,
  getAllowedClipboardActions,
  getAllowedItemActions,
  getItemPinboards,
} from "../lib/itemActions";
import {
  composeSearchKeyword,
  countLeadingPinnedItems,
  shouldRefreshCurrentGroup,
} from "../lib/listQuery";
import ClipboardCard from "./cards/ClipboardCard";
import ShelfCard from "./cards/ShelfCard";
import NoteModal from "./NoteModal";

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

/**
 * Clipboard history list: virtual scrolling + cards per type + paged loading of the visible range,
 * searching by the keyword (already debounced by Header).
 */
const List: FC = () => {
  const { t } = useTranslation("clipboard");
  const customGroups = useClipboardGroups();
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
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById,
    total,
  });
  const {
    clearMultiSelection,
    firstVisibleIndex,
    forgetMultiId,
    getActiveItem,
    isActiveIndex,
    multiIds,
    selectAfterDelete,
    selectedId,
    selectRangeTo,
    setFirstVisibleIndex,
    setSelectedId,
    toggleMultiSelected,
  } = selection;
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
  const actions = useItemActions({
    canDeleteItem,
    closePreview,
    findItemById,
    groupId,
    inFavoriteRange: range === "favorite",
    onItemRemoved: forgetMultiId,
    patchItemById,
    previewSession,
    reloadCurrentRange,
    removeItemById,
    selectAfterDelete,
  });
  const {
    applyFavorite,
    closeNote,
    copy,
    handleNoteSaved,
    moveToGroup,
    noteTarget,
    openLink,
    paste,
    runQuickAction,
  } = actions;
  const { isModifierPressed, isShiftPressed, resetModifiers } =
    useShelfKeyboard({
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
    // Ctrl+digit pastes and hides the shelf while Ctrl is still down: its keyup may never arrive.
    resetModifiers();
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
      applyFavorite(item.id, next);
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

    await moveToGroup(item, target.groupId, true);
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
        onClose={closeNote}
        onSaved={handleNoteSaved}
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
      paste(item.id, false, "quickPaste");
    };

    const handleOpenLink = () => {
      openLink(item.id, item.subKind === "email", "openLink", true);
    };

    const handleQuickAction = (action: ItemAction) => {
      return runQuickAction(item, action);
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
          paste(item.id, false, "middleClickPaste");
          return;
        }

        if (middleClick === "singleClickPastePlain") {
          setSelectedId(item.id);
          paste(item.id, true, "middleClickPastePlain");
          return;
        }

        if (middleClick === "singleClickCopy") {
          setSelectedId(item.id);
          copy(item.id, false, "middleClickCopy", true);
          return;
        }

        if (middleClick === "singleClickCopyPlain") {
          setSelectedId(item.id);
          copy(item.id, true, "middleClickCopyPlain", true);
        }

        return;
      }

      // A plain click goes back to a single selection, as in Paste.
      clearMultiSelection();
      setSelectedId(item.id);

      if (autoPaste === "singleClickPaste") {
        paste(item.id, false, "singleClickPaste");
        return;
      }

      if (autoPaste === "singleClickCopy") {
        copy(item.id, false, "singleClickCopy", true);
      }
    };

    const handleAuxClick = (event: ReactMouseEvent<HTMLDivElement>) => {
      if (event.button !== 1) return;

      event.preventDefault();
    };

    const handleDoubleClick = () => {
      if (autoPaste === "doubleClickPaste") {
        paste(item.id, false, "doubleClickPaste");
        return;
      }

      if (autoPaste === "doubleClickCopy") {
        copy(item.id, false, "doubleClickCopy", true);
      }
    };

    const deletable = canDeleteItem(item);
    const availableActions = getAllowedClipboardActions(
      item.availableActions,
      deletable,
    );
    const visibleQuickActions = getAllowedItemActions(quickActions, deletable);

    const isItemSelected = isActiveIndex(index, item.id);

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
          isSelected={isItemSelected}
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
   * Whether the item may be deleted: favorites / pinned items follow their own protection switch.
   */
  function canDeleteItem(item: ClipboardItem) {
    return canDeleteItemByRules(item, {
      deleteFavoriteItems,
      deleteFavoriteItemsOnlyInFavoriteGroup,
      deletePinnedItems,
      inFavoriteRange: range === "favorite",
    });
  }
};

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

export default List;
