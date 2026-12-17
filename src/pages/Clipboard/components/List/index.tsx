import { type FC, useRef } from "react";
import { useTranslation } from "react-i18next";
import {
  type TopItemListProps,
  Virtuoso,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useSnapshot } from "valtio";
import { listClipboardItemIds } from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { buildItemActionLabels } from "@/constants/itemActions";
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
import { useListRefresh } from "../../hooks/useListRefresh";
import { useSelectionRing } from "../../hooks/useSelectionRing";
import { useShelfKeyboard } from "../../hooks/useShelfKeyboard";
import { useShelfSelection } from "../../hooks/useShelfSelection";
import { getCurrentGroupName } from "../../lib/emptyDescription";
import { canDeleteItem as canDeleteItemByRules } from "../../lib/itemActions";
import {
  composeSearchKeyword,
  countLeadingPinnedItems,
} from "../../lib/listQuery";
import NoteModal from "../NoteModal";
import ListEmpty from "./ListEmpty";
import ListItem from "./ListItem";
import ListLoading from "./ListLoading";
import ListPlaceholder from "./ListPlaceholder";

/** ⌘ / Ctrl+A asks for this many ids; Rust caps it at the same number (the Paste Stack size). */
const SELECT_ALL_LIMIT = 500;

/**
 * Clipboard history list: virtual scrolling + cards per type + paged loading of the visible range,
 * searching by the keyword (already debounced by Header). The behaviour lives in the hooks: data
 * (`useClipboardItems`), selection, item actions and menu, keyboard, mouse, refresh, history jump,
 * drop and the ring; `ListItem` renders a row.
 */
const List: FC = () => {
  const { t } = useTranslation("clipboard");
  const customGroups = useClipboardGroups();
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemElementMapRef = useRef(new Map<string, HTMLDivElement>());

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
  // Paste-style shelf: horizontal card strip docked to the bottom of the screen.
  const isShelf = windowSettings.position === "bottom";
  const quickActionLabels = buildItemActionLabels(t);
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
    loadRange,
    loadedInitial,
    loading,
    patchItemById,
    reload,
    reloadCurrentRange,
    removeItemById,
    seededLocationId,
    total,
  } = useClipboardItems(itemQuery, jumpLocation);
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById,
    total,
  });
  const { firstVisibleIndex, getActiveItem, multiIds } = selection;
  const preview = useClipboardPreviewController({
    getActiveItem,
    itemElementMapRef,
    onHoverSelect: (id) => {
      if (!isHistoryJumpPending()) selection.setSelectedId(id);
    },
  });
  const { closePreview } = preview;
  const actions = useItemActions({
    canDeleteItem,
    closePreview,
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
      isShelf,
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
  const { placeRingAfterOpen, ringRef, rootRef } = useSelectionRing({
    firstVisibleIndex,
    getActiveItem,
    isShelf,
    itemElementMapRef,
    loadedInitial,
    selectedId: selection.selectedId,
    total,
  });
  const { handleAtTopStateChange } = useListRefresh({
    clearMultiSelection: selection.clearMultiSelection,
    closePreview,
    fileMaxCount: display.fileMaxCount,
    filterSnapshot: snapshot,
    holdActive: selection.holdActive,
    isHistoryJumpPending,
    loadedInitial,
    placeRingAfterOpen,
    redactSecrets: sensitive.redactSecrets,
    releaseActive: selection.releaseActive,
    reload,
    reloadCurrentRange,
    resetModifiers,
    setSelectedId: selection.setSelectedId,
    total,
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
    selection.setFirstVisibleIndex(startIndex);
    pageSizeRef.current = Math.max(1, endIndex - startIndex);

    preview.closeHoverPreviewForScroll();
    if (copyOrder && isHistoryJumpPending()) return;

    loadRange(startIndex, endIndex);
  };

  if (loading && !loadedInitial) return <ListLoading isShelf={isShelf} />;

  if (loadedInitial && total === 0) {
    return (
      <ListEmpty
        appFilter={appFilter}
        category={category}
        dateFilter={dateFilter}
        groupId={groupId}
        groupName={getCurrentGroupName(customGroups, groupId)}
        isShelf={isShelf}
        keyword={keyword}
        range={range}
      />
    );
  }

  return (
    <div
      className="relative flex-1 overflow-hidden"
      onPointerLeave={preview.handlePreviewAreaPointerLeave}
      ref={rootRef}
      role="listbox"
    >
      <VirtuosoScroller hideScrollbar={isShelf} wheelToHorizontal={isShelf}>
        {renderVirtuoso}
      </VirtuosoScroller>

      {isShelf && <div aria-hidden className="shelf-ring" ref={ringRef} />}

      {/* The shelf shows the count in its top bar; the narrow vertical list keeps it here. */}
      {!isShelf && multiIds.length > 0 && (
        <div
          className="pointer-events-none absolute right-3 bottom-2 z-10 rounded-full bg-ant-primary px-3 py-0.5 text-ant-bg-base text-xs shadow-md"
          role="status"
        >
          {t("shelf.multiSelected", { count: multiIds.length })}
        </div>
      )}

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
        components={isShelf ? SHELF_COMPONENTS : LIST_COMPONENTS}
        computeItemKey={computeItemKey}
        horizontalDirection={isShelf}
        itemContent={renderItemContent}
        rangeChanged={handleRangeChanged}
        ref={virtuosoRef}
        scrollerRef={scrollerRef}
        topItemCount={
          isShelf || copyOrder ? 0 : countLeadingPinnedItems(getItem)
        }
        totalCount={total}
      />
    );
  }

  function renderItemContent(index: number) {
    const item = getItem(index);
    if (!item) return <ListPlaceholder index={index} isShelf={isShelf} />;

    return (
      <ListItem
        actions={actions}
        customGroups={customGroups}
        deletable={canDeleteItem(item)}
        index={index}
        isHistoryJumpPending={isHistoryJumpPending}
        isModifierPressed={isModifierPressed}
        isShelf={isShelf}
        item={item}
        menu={menu}
        mouse={mouse}
        preview={preview}
        quickActionLabels={quickActionLabels}
        quickActions={content.itemActions}
        rootRef={registerItemElement(item.id)}
        selection={selection}
        showOriginalOnHover={content.showOriginalPreview}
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

// Stable references: Virtuoso reads `components` on every render and must never get `undefined`.
const LIST_COMPONENTS = { TopItemList };
const SHELF_COMPONENTS = {};

export default List;
