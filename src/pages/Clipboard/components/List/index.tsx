import { type FC, useCallback, useRef } from "react";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { useSnapshot } from "valtio";
import { listClipboardItemIds } from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import { useCardDrop } from "../../hooks/useCardDrop";
import { useClipboardItems } from "../../hooks/useClipboardItems";
import { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import { useHistoryLanding } from "../../hooks/useHistoryLanding";
import {
  canShowInHistory,
  useHistoryNavigation,
} from "../../hooks/useHistoryNavigation";
import { useItemActions } from "../../hooks/useItemActions";
import { useItemMenu } from "../../hooks/useItemMenu";
import { useItemMouse } from "../../hooks/useItemMouse";
import { useListMotion } from "../../hooks/useListMotion";
import { useListRefresh } from "../../hooks/useListRefresh";
import { useShelfKeyboard } from "../../hooks/useShelfKeyboard";
import { useShelfSelection } from "../../hooks/useShelfSelection";
import { useShelfSettled } from "../../hooks/useShelfSettled";
import { useShownView, useViewFadeIn } from "../../hooks/useShownView";
import { CARD_STEP } from "../../lib/cardLayout";
import { getCurrentGroupName } from "../../lib/emptyDescription";
import { canDeleteItem as canDeleteItemByRules } from "../../lib/itemActions";
import { composeSearchKeyword } from "../../lib/listQuery";
import NoteModal from "../NoteModal";
import ListEmpty from "./ListEmpty";
import ListItem from "./ListItem";
import ListLoading from "./ListLoading";
import ListPlaceholder from "./ListPlaceholder";
import ShelfOverlay from "./ShelfOverlay";

/** ⌘ / Ctrl+A asks for this many ids; Rust caps it at the same number (the Paste Stack size). */
const SELECT_ALL_LIMIT = 500;

/**
 * The strip of history cards: virtual scrolling + paged loading of the visible range, searching
 * by the keyword (already debounced by Header). The behaviour lives in the hooks: data
 * (`useClipboardItems`), selection, item actions and menu, keyboard, mouse, refresh, history jump,
 * drop and the ring; `ListItem` renders a card.
 */
const List: FC = () => {
  const customGroups = useClipboardGroups();
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemElementMapRef = useRef(new Map<string, HTMLDivElement>());
  const listRootRef = useRef<HTMLDivElement>(null);

  const snapshot = useSnapshot(clipboardViewState);
  const settings = useSnapshot(settingsState);
  const {
    appFilter,
    category,
    copyOrder,
    dateFilter,
    keyword,
    groupId,
    range,
  } = snapshot;
  const {
    finishLanding,
    historyLocation,
    isHistoryJumpPending,
    showInHistory,
  } = useHistoryNavigation();
  const {
    content,
    display,
    sensitive,
    window: windowSettings,
  } = settings.clipboard;
  /** About the cards in view, for PgUp / PgDn; set from Virtuoso's visible range. */
  const pageSizeRef = useRef(1);
  const itemQuery: ClipboardItemQuery = {
    copyOrder,
    dateFilter: dateFilter ?? void 0,
    favorite: range === "favorite" ? true : void 0,
    groupId: groupId ?? void 0,
    keyword: composeSearchKeyword(appFilter, keyword),
    sort: copyOrder ? void 0 : content.sort,
    typeFilter: category ?? void 0,
  };

  const jumpLocation = copyOrder ? historyLocation : null;
  const {
    findItemById,
    getItem,
    getItemIndexById,
    lastChangeRef,
    loadRange,
    loadedInitial,
    patchItemById,
    reload,
    reloadCurrentRange,
    removeItemById,
    seededLocationId,
    total,
    viewEpoch,
  } = useClipboardItems(itemQuery, jumpLocation);
  // Only the drawing holds the previous view's cards; everything below reads the live data.
  const shown = useShownView({ getItem, isReady: loadedInitial, total });
  const shownGetItem = shown?.getItem ?? getItem;
  const shownTotal = shown?.total ?? total;
  const isHeld = shown?.isHeld ?? false;
  useViewFadeIn(
    listRootRef,
    viewEpoch,
    copyOrder
      ? null
      : JSON.stringify([
          appFilter,
          category,
          dateFilter,
          groupId,
          range,
          content.sort,
        ]),
  );
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById,
    total,
  });
  const { getActiveItem, multiIds } = selection;
  const preview = useClipboardPreviewController({
    getActiveItem,
    itemElementMapRef,
    onHoverSelect: (id) => {
      if (!isHistoryJumpPending()) selection.setSelectedId(id);
    },
  });
  const { closePreview } = preview;
  const isSettled = useShelfSettled();
  const listMotion = useListMotion({
    getItemIndexById,
    isHistoryJumpPending,
    isSettled,
    itemElementMapRef,
    lastChangeRef,
  });
  const actions = useItemActions({
    canDeleteItem,
    closePreview,
    fadeOutCard: listMotion.fadeOutCard,
    findItemById,
    groupId,
    inFavoriteRange: range === "favorite",
    multiIds,
    onItemRemoved: selection.forgetMultiId,
    patchItemById,
    previewSession: preview.previewSession,
    reloadCurrentRange,
    removeItemById,
    selectAfterDelete: selection.selectAfterDelete,
    showInHistory,
  });
  const menu = useItemMenu({
    canDeleteItem,
    itemElementMapRef,
    offersShowInHistory: canShowInHistory(snapshot),
    selection,
  });
  const { isModifierPressed, isShiftPressed, resetModifiers } =
    useShelfKeyboard({
      actions,
      closePreview,
      getItem,
      getItemIndexById,
      getPageSize,
      handleKeyboardPreviewMove: preview.handleKeyboardPreviewMove,
      handlePreviewSpaceDown: preview.handlePreviewSpaceDown,
      isHistoryJumpPending,
      keyword,
      loadRange,
      loadSelectAllIds,
      openItemMenu: menu.openItemMenu,
      openPasteAsMenu: menu.openPasteAsMenu,
      previewSession: preview.previewSession,
      selection,
      total,
      virtuosoRef,
    });
  const mouse = useItemMouse({
    actions,
    autoPaste: content.autoPaste,
    closePreview,
    isModifierPressed,
    isShiftPressed,
    middleClick: content.middleClick,
    selection,
  });
  const { handleAtTopStateChange } = useListRefresh({
    clearMultiSelection: selection.clearMultiSelection,
    closePreview,
    fileMaxCount: display.fileMaxCount,
    filterSnapshot: snapshot,
    holdActive: selection.holdActive,
    isHistoryJumpPending,
    redactSecrets: sensitive.redactSecrets,
    releaseActive: selection.releaseActive,
    reload,
    reloadCurrentRange,
    resetModifiers,
    setSelectedId: selection.setSelectedId,
    virtuosoRef,
    windowSettings,
  });

  // After `useClipboardItems` and `useListRefresh`: their effects must run before this one.
  useHistoryLanding({
    finishLanding,
    getItem,
    isHistoryJumpPending,
    loadRange,
    location: jumpLocation,
    reloadCurrentRange,
    seededLocationId,
    selection,
    virtuosoRef,
  });

  /**
   * Keys cards by item id, so a card keeps its DOM node when its position changes; a card still
   * loading is keyed by its index. Virtuoso passes no item here: the list has no `data`.
   */
  const computeItemKey = useCallback(
    (index: number) => {
      return shownGetItem(index)?.id ?? `placeholder-${index}`;
    },
    [shownGetItem],
  );

  useCardDrop({
    applyFavorite: actions.applyFavorite,
    customGroups,
    findItemById,
    moveToGroup: actions.moveToGroup,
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
    // Held cards are the previous view's: their offsets mean nothing to the new query.
    if (isHeld) return;

    selection.setFirstVisibleIndex(startIndex);
    pageSizeRef.current = Math.max(1, endIndex - startIndex);

    preview.closeHoverPreviewForScroll();
    if (copyOrder && isHistoryJumpPending()) return;

    loadRange(startIndex, endIndex);
  };

  if (!shown) return <ListLoading />;

  if (loadedInitial && total === 0) {
    return (
      <ListEmpty
        appFilter={appFilter}
        category={category}
        dateFilter={dateFilter}
        groupId={groupId}
        groupName={getCurrentGroupName(customGroups, groupId)}
        keyword={keyword}
        range={range}
      />
    );
  }

  return (
    <div
      className="relative flex-1 overflow-hidden"
      inert={isHeld}
      onPointerLeave={preview.handlePreviewAreaPointerLeave}
      ref={listRootRef}
      role="listbox"
    >
      <VirtuosoScroller
        hideScrollbar
        // A new view starts from its first card.
        key={viewEpoch}
        overlay={
          <ShelfOverlay
            activeIndex={selection.activeIndex}
            activeItemId={
              selection.activeIndex === null
                ? null
                : (getItem(selection.activeIndex)?.id ?? null)
            }
            isAnimated={isSettled}
            leavingLayerRef={listMotion.leavingLayerRef}
          />
        }
        wheelToHorizontal
      >
        {renderVirtuoso}
      </VirtuosoScroller>

      <NoteModal
        item={actions.noteTarget}
        onClose={actions.closeNote}
        onSaved={actions.handleNoteSaved}
      />
    </div>
  );

  function renderVirtuoso(props: VirtuosoScrollerChildrenProps) {
    const { scrollerRef } = props;

    return (
      <Virtuoso
        atTopStateChange={handleAtTopStateChange}
        computeItemKey={computeItemKey}
        // Cards not measured yet are one step wide: the ring's place follows from the index,
        // which holds only if Virtuoso does not estimate them at the wider first slot.
        defaultItemHeight={CARD_STEP}
        horizontalDirection
        itemContent={renderItemContent}
        rangeChanged={handleRangeChanged}
        ref={virtuosoRef}
        scrollerRef={scrollerRef}
        totalCount={shownTotal}
      />
    );
  }

  function renderItemContent(index: number) {
    const item = shownGetItem(index);
    if (!item) return <ListPlaceholder index={index} />;

    return (
      <ListItem
        actions={actions}
        customGroups={customGroups}
        deletable={canDeleteItem(item)}
        index={index}
        isHistoryJumpPending={isHistoryJumpPending}
        item={item}
        menu={menu}
        motion={listMotion.gate}
        mouse={mouse}
        preview={preview}
        rootRef={registerItemElement(item.id)}
        selection={selection}
      />
    );
  }

  function getPageSize() {
    return pageSizeRef.current;
  }

  /**
   * The first cards of the whole view for ⌘ / Ctrl+A, in list order; Rust caps the count.
   */
  function loadSelectAllIds() {
    return listClipboardItemIds({ ...itemQuery, limit: SELECT_ALL_LIMIT });
  }

  /**
   * Whether the item may be deleted: favorites / pinned items follow their own protection switch.
   */
  function canDeleteItem(item: ClipboardItem) {
    return canDeleteItemByRules(item, {
      deleteFavoriteItems: content.deleteFavoriteItems,
      deleteFavoriteItemsOnlyInFavoriteGroup:
        content.deleteFavoriteItemsOnlyInFavoriteGroup,
      deletePinnedItems: content.deletePinnedItems,
      inFavoriteRange: range === "favorite",
    });
  }
};

export default List;
