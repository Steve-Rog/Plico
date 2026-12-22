import { AnimatePresence } from "motion/react";
import { type FC, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import { useSnapshot } from "valtio";
import { listClipboardItemIds } from "@/commands";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
  type VirtuosoScrollerRef,
} from "@/components/VirtuosoScroller";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import { shelfOverviewState } from "@/stores/shelfOverview";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { useCardDrop } from "../../hooks/useCardDrop";
import { useCardFlip } from "../../hooks/useCardFlip";
import { useClipboardItems } from "../../hooks/useClipboardItems";
import { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import { useHistoryLanding } from "../../hooks/useHistoryLanding";
import {
  canShowInHistory,
  useHistoryNavigation,
} from "../../hooks/useHistoryNavigation";
import { useHoverHaptic } from "../../hooks/useHoverHaptic";
import { useItemActions } from "../../hooks/useItemActions";
import { useItemMenu } from "../../hooks/useItemMenu";
import { useItemMouse } from "../../hooks/useItemMouse";
import { useLiftMotion } from "../../hooks/useLiftMotion";
import { useListMotion } from "../../hooks/useListMotion";
import { useListRefresh } from "../../hooks/useListRefresh";
import { usePinch } from "../../hooks/usePinch";
import { useSecretReveal } from "../../hooks/useSecretReveal";
import { useShelfKeyboard } from "../../hooks/useShelfKeyboard";
import { useShelfOpening } from "../../hooks/useShelfOpening";
import { useShelfSelection } from "../../hooks/useShelfSelection";
import { useShelfSettled } from "../../hooks/useShelfSettled";
import { useShownView, useViewFadeIn } from "../../hooks/useShownView";
import { CARD_STEP } from "../../lib/cardLayout";
import { fadeOpacity } from "../../lib/cardWear";
import { getCurrentGroupName } from "../../lib/emptyDescription";
import { isLongJump } from "../../lib/fastScroll";
import { canDeleteItem as canDeleteItemByRules } from "../../lib/itemActions";
import { composeSearchKeyword } from "../../lib/listQuery";
import { getTimelineMode, timelineBucket } from "../../lib/timeline";
import NoteModal from "../NoteModal";
import FastScrollPill from "./FastScrollPill";
import ListEmpty from "./ListEmpty";
import ListItem from "./ListItem";
import ListLoading from "./ListLoading";
import ListPlaceholder from "./ListPlaceholder";
import Overview, { type OverviewHandle } from "./Overview";
import SelectionDeck from "./SelectionDeck";
import ShelfOverlay from "./ShelfOverlay";
import TimelineSticky from "./TimelineSticky";

/** ⌘ / Ctrl+A asks for this many ids; Rust caps it at the same number (the Paste Stack size). */
const SELECT_ALL_LIMIT = 500;

function setOverviewOpen(isOpen: boolean) {
  shelfOverviewState.isOpen = isOpen;
}

/**
 * The strip of history cards: virtual scrolling + paged loading of the visible range, searching
 * by the keyword (already debounced by Header). The behaviour lives in the hooks: data
 * (`useClipboardItems`), selection, item actions and menu, keyboard, mouse, refresh, history jump,
 * drop and the ring; `ListItem` renders a card.
 */
const List: FC = () => {
  const customGroups = useClipboardGroups();
  const { i18n, t } = useTranslation("clipboard");
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const itemElementMapRef = useRef(new Map<string, HTMLDivElement>());
  const listRootRef = useRef<HTMLDivElement>(null);
  const [openingId, setOpeningId] = useState<number>();
  const [timelineScroller, setTimelineScroller] =
    useState<VirtuosoScrollerRef>(null);
  const [timelineStartIndex, setTimelineStartIndex] = useState(0);
  const [pillJumpAt, setPillJumpAt] = useState<number | null>(null);
  const [timelineNow, setTimelineNow] = useState(() => {
    return new Date();
  });

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, visible } = event.payload;
    if (label === WINDOW_LABEL.CLIPBOARD && visible) setTimelineNow(new Date());
  });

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
    history,
    sensitive,
    tickets,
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
    isThumbnailPending,
    lastChangeRef,
    loadRange,
    loadedInitial,
    loadedOrder,
    loading,
    loadingMore,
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
  // The order of the rows drawn: a held view keeps the previous order until the new page lands.
  const shownTimelineMode = getTimelineMode(loadedOrder);
  const locale = i18n.language;

  const bucketOf = useCallback(
    (item: ClipboardItem) => {
      return timelineBucket(item, shownTimelineMode, timelineNow, locale, t);
    },
    [locale, shownTimelineMode, t, timelineNow],
  );

  const getTimelineBucket = useCallback(
    (index: number) => {
      const item = shownGetItem(index);

      return item ? bucketOf(item) : null;
    },
    [bucketOf, shownGetItem],
  );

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
    openingId === void 0,
  );
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById,
    total,
  });
  const { getActiveItem, multiIds } = selection;
  const overviewRef = useRef<OverviewHandle>(null);
  const isOverviewOpen = useSnapshot(shelfOverviewState).isOpen;
  const tickHaptic = useHoverHaptic();
  const preview = useClipboardPreviewController({
    getActiveItem,
    itemElementMapRef,
    onHoverSelect: (id) => {
      if (isHistoryJumpPending()) return;

      if (getActiveItem()?.id !== id) tickHaptic();
      selection.setSelectedId(id);
    },
  });
  const { closePreview } = preview;
  const { isSettled: settled, settleLater } = useShelfSettled();
  const isSettled = settled && openingId === void 0;
  const listMotion = useListMotion({
    getItemIndexById,
    isHistoryJumpPending,
    isSettled,
    itemElementMapRef,
    lastChangeRef,
  });
  const { pasteWithLift } = useLiftMotion({ itemElementMapRef });
  const actions = useItemActions({
    canDeleteItem,
    closePreview,
    fadeOutCard: listMotion.fadeOutCard,
    findItemById,
    groupId,
    inFavoriteRange: range === "favorite",
    multiIds,
    onItemRemoved: selection.forgetMultiId,
    pasteWithLift,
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
    ticketAddress: tickets.address,
  });
  const cardFlip = useCardFlip({
    activeItemId: getActiveItem()?.id ?? null,
    hasMultiSelection: multiIds.length > 1,
    paste: (id) => {
      return actions.paste(id, false, "qrPaste");
    },
    pasteAs: actions.pasteAs,
  });
  const secretReveal = useSecretReveal({
    activeItemId: getActiveItem()?.id ?? null,
  });
  const { isModifierPressed, isShiftPressed, jumpTo, resetModifiers } =
    useShelfKeyboard({
      actions,
      closePreview,
      flip: cardFlip,
      getItem,
      getItemIndexById,
      getPageSize,
      handleKeyboardPreviewMove: preview.handleKeyboardPreviewMove,
      handlePreviewSpaceDown: preview.handlePreviewSpaceDown,
      isHistoryJumpPending,
      isSecretHeld: secretReveal.isHeld,
      keyword,
      loadRange,
      loadSelectAllIds,
      onJump: handleJump,
      openItemMenu: menu.openItemMenu,
      openPasteAsMenu: menu.openPasteAsMenu,
      overviewRef,
      previewSession: preview.previewSession,
      redactSecrets: sensitive.redactSecrets,
      revealSecret: secretReveal.reveal,
      selection,
      ticketAddress: tickets.address,
      toggleOverview,
      total,
      virtuosoRef,
    });
  usePinch((target) => {
    if (target === "overview") setOverviewOpen(true);
    else overviewRef.current?.pick();
  });

  const mouse = useItemMouse({
    actions: { copy: actions.copy, paste: pasteByMouse },
    autoPaste: content.autoPaste,
    closePreview,
    isModifierPressed,
    isShiftPressed,
    middleClick: content.middleClick,
    selection,
  });
  const { handleAtTopStateChange, holdOpeningUpdates } = useListRefresh({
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
    setOpeningId,
    setSelectedId: selection.setSelectedId,
    virtuosoRef,
    windowSettings,
  });

  useShelfOpening(
    openingId,
    {
      getItem,
      isThumbnailPending,
      itemElements: itemElementMapRef.current,
      ready: loadedInitial && !isHeld && !loading && !loadingMore,
      scroller: timelineScroller,
      scrollToStart: windowSettings.scrollToTopOnOpen,
      total,
    },
    () => {
      const releaseUpdates = holdOpeningUpdates();

      return () => {
        settleLater(releaseUpdates);
        setOpeningId(void 0);
      };
    },
  );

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

  // Nothing to look at from above, and Esc must go on closing the filters.
  useEffect(() => {
    if (loadedInitial && total === 0) setOverviewOpen(false);
  }, [loadedInitial, total]);

  useEffect(() => {
    if (isOverviewOpen) closePreview("overview");
  }, [closePreview, isOverviewOpen]);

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
    <div className="relative flex flex-1 overflow-hidden">
      <div
        className={cn(
          "relative min-w-0 flex-1 transition-opacity duration-$motion-move ease-$motion-ease-out motion-reduce:transition-none",
          {
            // Hidden at once, faded back in: the overview's glass shows what is under it.
            "invisible opacity-0": isOverviewOpen,
          },
        )}
        inert={isHeld || isOverviewOpen}
        onPointerLeave={preview.handlePreviewAreaPointerLeave}
        ref={listRootRef}
        role="listbox"
      >
        <VirtuosoScroller
          hideScrollbar
          // A new view starts from its first card.
          key={viewEpoch}
          onScrollerChange={setTimelineScroller}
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

        {shownTimelineMode && (
          <TimelineSticky
            getBucket={getTimelineBucket}
            onIndexChange={setTimelineStartIndex}
            scroller={timelineScroller}
          />
        )}

        {shownTimelineMode && (
          <FastScrollPill
            getBucket={getTimelineBucket}
            jumpAt={pillJumpAt}
            scroller={timelineScroller}
          />
        )}

        <AnimatePresence>
          {multiIds.length > 1 && (
            <SelectionDeck
              activeItemId={getActiveItem()?.id ?? null}
              findItemById={findItemById}
              ids={multiIds}
              itemElementMapRef={itemElementMapRef}
              redactSecrets={sensitive.redactSecrets}
            />
          )}
        </AnimatePresence>
      </div>

      <AnimatePresence>
        {isOverviewOpen && (
          <Overview
            activeIndex={selection.activeIndex ?? selection.firstVisibleIndex}
            bucketOf={bucketOf}
            itemElementMapRef={itemElementMapRef}
            onClose={closeOverview}
            onPick={goToCard}
            query={itemQuery}
            redactSecrets={sensitive.redactSecrets}
            ref={overviewRef}
            total={total}
          />
        )}
      </AnimatePresence>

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

    const timelineLabel = timelineLabelAt(index);

    return (
      <ListItem
        actions={actions}
        customGroups={customGroups}
        deletable={canDeleteItem(item)}
        flip={cardFlip.flip?.itemId === item.id ? cardFlip.flip : null}
        index={index}
        isHistoryJumpPending={isHistoryJumpPending}
        isShelfShown={isSettled}
        item={item}
        menu={menu}
        motion={listMotion.gate}
        mouse={mouse}
        onShowQr={showQr}
        opacity={fadeOpacity(item, history.retention, timelineNow)}
        preview={preview}
        redactSecrets={sensitive.redactSecrets}
        rootRef={registerItemElement(item.id)}
        secretReveal={secretReveal}
        selection={selection}
        timelineLabel={timelineLabel}
      />
    );
  }

  /**
   * Draws a label above a group start only after the group shown at the left edge.
   */
  function timelineLabelAt(index: number) {
    if (!shownTimelineMode || index <= timelineStartIndex) return void 0;

    const bucket = getTimelineBucket(index);
    const previous = getTimelineBucket(index - 1);

    return bucket && previous && bucket.key !== previous.key
      ? bucket.label
      : void 0;
  }

  /**
   * A key jump over more than three cards shows the time pill.
   */
  function handleJump(from: number, to: number) {
    if (shownTimelineMode && isLongJump(from, to))
      setPillJumpAt(performance.now());
  }

  /**
   * A click that pastes a turned card pastes the format it shows.
   */
  function pasteByMouse(...args: Parameters<typeof actions.paste>) {
    const [id, plain] = args;
    if (!plain && cardFlip.flip?.itemId === id) return cardFlip.paste();

    return actions.paste(...args);
  }

  /** The QR button: like a plain click, its card becomes the only selected one. */
  function showQr(item: ClipboardItem) {
    selection.clearMultiSelection();
    selection.setSelectedId(item.id);
    void cardFlip.open(item, 1, "none", true);
  }

  function toggleOverview() {
    setOverviewOpen(!shelfOverviewState.isOpen);
  }

  function closeOverview() {
    setOverviewOpen(false);
  }

  /** Back to the shelf, on the card picked in the overview. */
  function goToCard(index: number) {
    setOverviewOpen(false);
    jumpTo(index);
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
