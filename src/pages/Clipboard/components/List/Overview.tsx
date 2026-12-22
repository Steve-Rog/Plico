import { useUnmount } from "ahooks";
import {
  type CSSProperties,
  type FC,
  type Ref,
  type RefObject,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso, type VirtuosoHandle } from "react-virtuoso";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import {
  animationTiming,
  prefersReducedMotion,
  SHELF_CLEAR_AFTER_HIDE_MS,
} from "@/utils/motion";
import { useOverviewItems } from "../../hooks/useOverviewItems";
import { cardTint } from "../../lib/cardTint";
import {
  columnOf,
  moveInOverview,
  type OverviewMove,
  overviewColumns,
} from "../../lib/overview";
import type { TimelineBucket } from "../../lib/timeline";
import MiniCardBody from "../cards/MiniCardBody";

/** Px from one column to the next (`w-38`). */
const COLUMN_STEP = 152;
/** Mini cards drawn this long after the opening, ms, still fly in; later ones just scroll in. */
const ENTRANCE_MS = 400;

export interface OverviewHandle {
  move: (move: OverviewMove) => void;
  /** Goes to the highlighted card. */
  pick: () => void;
}

interface OverviewProps {
  /** Index of the card highlighted in the shelf. */
  activeIndex: number;
  bucketOf: (item: ClipboardItem) => TimelineBucket | null;
  /** The cards of the shelf: the mini cards fly out of the visible ones. */
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
  onClose: () => void;
  onPick: (index: number) => void;
  query: ClipboardItemQuery;
  redactSecrets: boolean;
  ref: Ref<OverviewHandle>;
  total: number;
}

/**
 * The whole view as mini cards, grouped by time in columns. Picking one goes to its card in the
 * shelf; nothing is pasted from here.
 */
const Overview: FC<OverviewProps> = (props) => {
  const {
    activeIndex,
    bucketOf,
    itemElementMapRef,
    onClose,
    onPick,
    query,
    redactSecrets,
    ref,
    total,
  } = props;
  const { t } = useTranslation("clipboard");
  const virtuosoRef = useRef<VirtuosoHandle>(null);
  const hideTimerRef = useRef(0);
  const [openedAt] = useState(() => {
    return performance.now();
  });
  const [wantedIndex, setWantedIndex] = useState(activeIndex);
  const { items, loadMore } = useOverviewItems(query, total, activeIndex);
  const columns = overviewColumns(items, bucketOf);
  const index = Math.max(0, Math.min(wantedIndex, items.length - 1));

  useImperativeHandle(ref, () => {
    return {
      move: (move) => {
        const next = moveInOverview(columns, index, move);
        setWantedIndex(next);
        virtuosoRef.current?.scrollIntoView({
          behavior: "auto",
          index: columnOf(columns, next),
        });
      },
      pick: () => {
        if (items.length > 0) onPick(index);
      },
    };
  });

  // A new search starts from its first card.
  const viewKey = JSON.stringify(query);
  const viewKeyRef = useRef(viewKey);
  useEffect(() => {
    if (viewKeyRef.current === viewKey) return;

    viewKeyRef.current = viewKey;
    setWantedIndex(0);
    virtuosoRef.current?.scrollToIndex(0);
  }, [viewKey]);

  // The next opening of the shelf shows the cards.
  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    window.clearTimeout(hideTimerRef.current);
    if (visible) {
      onClose();
      return;
    }

    hideTimerRef.current = window.setTimeout(
      onClose,
      SHELF_CLEAR_AFTER_HIDE_MS,
    );
  });

  useUnmount(() => {
    window.clearTimeout(hideTimerRef.current);
  });

  const renderColumn = (columnIndex: number) => {
    const column = columns[columnIndex];
    if (!column) return null;

    return (
      <div
        className={cn("flex h-full w-38 flex-col whitespace-normal pr-2 pb-3", {
          "ml-5": columnIndex === 0,
        })}
      >
        <span className="block h-6 shrink-0 whitespace-nowrap font-semibold text-ant-secondary text-xs leading-5">
          {/* Never empty: the columns line up on their first line of text. */}
          {column.label ?? "\u00a0"}
        </span>
        <div className="grid min-h-0 flex-1 grid-rows-3 gap-1.5">
          {column.items.map((item, row) => {
            const itemIndex = column.start + row;

            return (
              <OverviewCard
                from={itemElementMapRef.current.get(item.id)}
                isActive={itemIndex === index}
                isEntering={performance.now() - openedAt < ENTRANCE_MS}
                isLocked={item.isSensitive && redactSecrets}
                item={item}
                key={item.id}
                onHover={() => {
                  setWantedIndex(itemIndex);
                }}
                onPick={() => {
                  onPick(itemIndex);
                }}
              />
            );
          })}
        </div>
      </div>
    );
  };

  const renderVirtuoso = (scrollerProps: VirtuosoScrollerChildrenProps) => {
    const { scrollerRef } = scrollerProps;

    return (
      <Virtuoso
        computeItemKey={(columnIndex) => {
          return columns[columnIndex]?.items[0].id ?? columnIndex;
        }}
        defaultItemHeight={COLUMN_STEP}
        endReached={loadMore}
        horizontalDirection
        initialTopMostItemIndex={{
          align: "center",
          index: columnOf(columns, index),
        }}
        itemContent={renderColumn}
        ref={virtuosoRef}
        scrollerRef={scrollerRef}
        totalCount={columns.length}
      />
    );
  };

  return (
    <div
      aria-label={t("header.overview")}
      className="absolute inset-0 z-20"
      role="listbox"
    >
      {columns.length > 0 && (
        <VirtuosoScroller hideScrollbar wheelToHorizontal>
          {renderVirtuoso}
        </VirtuosoScroller>
      )}
    </div>
  );
};

interface OverviewCardProps {
  /** The shelf card it stands for, when on screen. */
  from: HTMLElement | undefined;
  isActive: boolean;
  isEntering: boolean;
  isLocked: boolean;
  item: ClipboardItem;
  onHover: () => void;
  onPick: () => void;
}

/**
 * One mini card. While the overview opens it shrinks out of its own card, or fades in when that
 * card is not on screen.
 */
const OverviewCard: FC<OverviewCardProps> = (props) => {
  const { from, isActive, isEntering, isLocked, item, onHover, onPick } = props;
  const rootRef = useRef<HTMLButtonElement>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: comes in once, from where its card is then
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root || !isEntering || prefersReducedMotion()) return;

    const start = from?.getBoundingClientRect();
    const end = root.getBoundingClientRect();
    const isOnScreen = start && start.right > 0 && start.left < innerWidth;
    const x = start
      ? start.left + start.width / 2 - end.left - end.width / 2
      : 0;
    const y = start
      ? start.top + start.height / 2 - end.top - end.height / 2
      : 0;
    root.animate(
      isOnScreen && end.width > 0
        ? [
            {
              opacity: 0.4,
              transform: `translate(${x}px, ${y}px) scale(${start.width / end.width}, ${start.height / end.height})`,
            },
            { opacity: 1, transform: "none" },
          ]
        : [
            { opacity: 0, transform: "scale(1.2)" },
            { opacity: 1, transform: "none" },
          ],
      { ...animationTiming("move", "out"), duration: 320 },
    );
  }, []);

  return (
    <button
      aria-selected={isActive}
      className={cn(
        "shelf-mini-card relative flex min-h-0 w-full cursor-pointer flex-col overflow-hidden rounded-2.5 p-2 text-left text-ant-text",
        { "shelf-mini-card-active": isActive },
      )}
      onClick={onPick}
      // A move, not an enter: cards sliding under a still pointer must not take the highlight.
      onPointerMove={isActive ? void 0 : onHover}
      ref={rootRef}
      role="option"
      style={{ "--card-tint": cardTint(item) } as CSSProperties}
      tabIndex={-1}
      type="button"
    >
      <MiniCardBody isLocked={isLocked} item={item} lines={3} />
    </button>
  );
};

export default Overview;
