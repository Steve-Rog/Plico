import type {
  FC,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
} from "react";
import { useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import {
  type TopItemListProps,
  Virtuoso,
  type VirtuosoHandle,
} from "react-virtuoso";
import { useSnapshot } from "valtio";
import { listClipboardItemIds, popupClipboardItemMenu } from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { buildItemActionLabels } from "@/constants/itemActions";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { clipboardViewState, exitCopyOrder } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import type {
  ClipboardAction,
  ClipboardItem,
  ClipboardItemQuery,
} from "@/types/clipboard";
import type { ItemAction } from "@/types/settings";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { useCardDrop } from "../../hooks/useCardDrop";
import { useClipboardItems } from "../../hooks/useClipboardItems";
import { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import {
  canShowInHistory,
  useHistoryNavigation,
} from "../../hooks/useHistoryNavigation";
import { useItemActions } from "../../hooks/useItemActions";
import { useItemMouse } from "../../hooks/useItemMouse";
import { useListRefresh } from "../../hooks/useListRefresh";
import { useSelectionRing } from "../../hooks/useSelectionRing";
import { useShelfKeyboard } from "../../hooks/useShelfKeyboard";
import { useShelfSelection } from "../../hooks/useShelfSelection";
import { getCurrentGroupName } from "../../lib/emptyDescription";
import {
  canDeleteItem as canDeleteItemByRules,
  getAllowedClipboardActions,
  getAllowedItemActions,
  getItemPinboards,
} from "../../lib/itemActions";
import {
  composeSearchKeyword,
  countLeadingPinnedItems,
} from "../../lib/listQuery";
import ClipboardCard from "../cards/ClipboardCard";
import ShelfCard from "../cards/ShelfCard";
import NoteModal from "../NoteModal";
import ListEmpty from "./ListEmpty";
import ListPlaceholder from "./ListPlaceholder";

/** Shortcut keys of the first 10 items: index 0-8 → 1-9, index 9 → 0 */
const KEY_HINTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
/** Stand-in cards shown before the first page arrives: more than fit on a wide screen. */
const LOADING_PLACEHOLDERS = [0, 1, 2, 3, 4, 5, 6, 7];

/** ⌘ / Ctrl+A asks for this many ids; Rust caps it at the same number (the Paste Stack size). */
const SELECT_ALL_LIMIT = 500;

/** A keyboard-opened menu starts this far below the card's top edge (CSS px). */
const MENU_ANCHOR_INSET = 24;

/**
 * Clipboard history list: virtual scrolling + cards per type + paged loading of the visible range,
 * searching by the keyword (already debounced by Header). The behaviour lives in the hooks: data
 * (`useClipboardItems`), selection, item actions, keyboard, mouse, refresh, drop and the ring.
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
  const centeredLocationIdRef = useRef<string | null>(null);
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
  } = useClipboardItems(itemQuery, copyOrder ? historyLocation : null);
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById,
    total,
  });
  const {
    firstVisibleIndex,
    getActiveItem,
    isActiveIndex,
    multiIds,
    setFirstVisibleIndex,
  } = selection;
  const multiIdSet = useMemo(() => {
    return new Set(multiIds);
  }, [multiIds]);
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
      openItemMenu: openItemMenuFromKeyboard,
      openPasteAsMenu,
      previewSession: preview.previewSession,
      selection,
      total,
      virtuosoRef,
    });
  const { handleItemAuxClick, handleItemDoubleClick, handleItemMouseDown } =
    useItemMouse({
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

  // The cache seed and the filter-change selection reset run before this effect.
  useEffect(() => {
    if (!copyOrder || !historyLocation) {
      centeredLocationIdRef.current = null;
      return;
    }

    if (!isHistoryJumpPending()) return;

    const { id, index } = historyLocation;
    if (seededLocationId !== id) return;

    if (centeredLocationIdRef.current === id) {
      if (finishLanding(id)) {
        reloadCurrentRange();
      } else {
        loadRange(index, index);
      }
      return;
    }

    if (getItem(index)?.id !== id) {
      exitCopyOrder();
      return;
    }

    if (!virtuosoRef.current) return;

    centeredLocationIdRef.current = id;
    selection.setSelectedId(id);
    virtuosoRef.current.scrollToIndex({
      align: "center",
      behavior: "auto",
      index,
    });
  }, [
    copyOrder,
    finishLanding,
    getItem,
    historyLocation,
    isHistoryJumpPending,
    loadRange,
    reloadCurrentRange,
    seededLocationId,
    selection,
  ]);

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
    setFirstVisibleIndex(startIndex);
    pageSizeRef.current = Math.max(1, endIndex - startIndex);

    preview.closeHoverPreviewForScroll();
    if (copyOrder && isHistoryJumpPending()) return;

    loadRange(startIndex, endIndex);
  };

  if (loading && !loadedInitial) {
    return (
      // The size of the cards about to arrive, so nothing jumps when they do.
      <div
        aria-busy="true"
        aria-label={t("shelf.loading")}
        className={cn("flex flex-1 overflow-hidden", {
          "flex-col": !isShelf,
        })}
        role="status"
      >
        {LOADING_PLACEHOLDERS.map((index) => {
          return (
            <ListPlaceholder index={index} isShelf={isShelf} key={index} />
          );
        })}
      </div>
    );
  }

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

    const relativeIndex = index - firstVisibleIndex;
    const hintKey =
      relativeIndex >= 0 && relativeIndex < 10
        ? KEY_HINTS[relativeIndex]
        : void 0;
    const deletable = canDeleteItem(item);
    const availableActions = getMenuActions(item, deletable);

    const handlePointerEnter = (event: ReactPointerEvent<HTMLDivElement>) => {
      preview.handleItemPointerEnter(item, event);
    };

    const handlePointerLeave = () => {
      preview.handleItemPointerLeave();
    };

    const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
      preview.handleItemPointerMove(item, event);
    };

    const handleMouseDown = (event: ReactMouseEvent<HTMLDivElement>) => {
      if (isHistoryJumpPending()) return;

      handleItemMouseDown(item, index, event);
    };

    const handleAuxClick: typeof handleItemAuxClick = (...args) => {
      if (!isHistoryJumpPending()) handleItemAuxClick(...args);
    };

    const handleDoubleClick = () => {
      if (isHistoryJumpPending()) return;

      handleItemDoubleClick(item);
    };

    const handleQuickPaste = () => {
      if (isHistoryJumpPending()) return;

      actions.paste(item.id, false, "quickPaste");
    };

    if (isShelf) {
      return (
        // Square cards: the width matches the height the 340 px shelf leaves for a card
        // (`SHELF_HEIGHT_LOGICAL` in Rust). A fixed width keeps the virtual list's measurements stable;
        // the first slot is wider by its leading inset, so every card has the same size.
        <div
          className={cn("h-full py-3 pr-4", {
            "w-75": index !== 0,
            "w-80 pl-5": index === 0,
          })}
        >
          <ShelfCard
            availableActions={availableActions}
            enterOrder={relativeIndex}
            hintKey={hintKey}
            isMultiSelected={multiIdSet.has(item.id)}
            isSelected={isActiveIndex(index, item.id)}
            item={item}
            onAuxClick={handleAuxClick}
            onDoubleClick={handleDoubleClick}
            onMouseDown={handleMouseDown}
            onPointerEnter={handlePointerEnter}
            onPointerLeave={handlePointerLeave}
            onPointerMove={handlePointerMove}
            onQuickPaste={hintKey ? handleQuickPaste : void 0}
            pasteAsIds={getPasteAsIds(item.id)}
            pinboards={getItemPinboards(item, customGroups)}
            rootRef={registerItemElement(item.id)}
          />
        </div>
      );
    }

    const handleOpenLink = () => {
      actions.openLink(item.id, item.subKind === "email", "openLink", true);
    };

    const handleQuickAction = (action: ItemAction) => {
      if (isHistoryJumpPending()) return;

      return actions.runQuickAction(item, action);
    };

    return (
      <div className={cn("px-3", { "pt-3": index !== 0 })}>
        <ClipboardCard
          availableActions={availableActions}
          hintKey={hintKey}
          isLinkActive={isModifierPressed}
          isSelected={isActiveIndex(index, item.id)}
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
          pasteAsIds={getPasteAsIds(item.id)}
          quickActionLabels={quickActionLabels}
          quickActions={getAllowedItemActions(content.itemActions, deletable)}
          rootRef={registerItemElement(item.id)}
          showOriginalOnHover={content.showOriginalPreview}
        />
      </div>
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
   * Shift+F10 / the Menu key: the card's context menu, at the card instead of the cursor.
   */
  function openItemMenuFromKeyboard(item: ClipboardItem) {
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
  }

  /**
   * Both menu entry points use the right-clicked card when it is outside a multi-selection.
   */
  function getMenuActions(
    item: ClipboardItem,
    deletable: boolean,
  ): ClipboardAction[] {
    const actions =
      getAllowedClipboardActions(item.availableActions, deletable) ?? [];
    if (!canShowInHistory(snapshot) || getPasteAsIds(item.id)) return actions;

    return [...actions, "showInHistory"];
  }

  /**
   * The multi-selection a card belongs to, for its menu's "paste as"; none for a lone card.
   */
  function getPasteAsIds(id: string) {
    if (multiIds.length < 2 || !multiIdSet.has(id)) return void 0;

    return multiIds;
  }

  /**
   * ⌥ / Alt+Enter: a menu of only the "paste as" formats, at the card. With a multi-selection
   * they convert the selected cards, as Enter pastes them: the menu's item is then a selected
   * card. Rust decides the formats and shows nothing when none applies.
   */
  function openPasteAsMenu(item: ClipboardItem) {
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
  }

  /**
   * Where a keyboard-opened menu goes: the top middle of the card, or the cursor when the card
   * is not rendered.
   */
  function getMenuAnchor(item: ClipboardItem) {
    const rect = itemElementMapRef.current
      .get(item.id)
      ?.getBoundingClientRect();

    return rect
      ? { x: rect.left + rect.width / 2, y: rect.top + MENU_ANCHOR_INSET }
      : void 0;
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
