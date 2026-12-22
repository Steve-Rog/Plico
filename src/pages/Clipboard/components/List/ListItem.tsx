import { useMemoizedFn } from "ahooks";
import {
  type CSSProperties,
  type FC,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
  useCallback,
  useMemo,
  useRef,
} from "react";
import { shelfOverviewState } from "@/stores/shelfOverview";
import type { ClipboardGroupRecord, ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { useCardMotion } from "../../hooks/useCardMotion";
import { useCardTurn } from "../../hooks/useCardTurn";
import type { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import type { useItemActions } from "../../hooks/useItemActions";
import type { useItemMenu } from "../../hooks/useItemMenu";
import type { useItemMouse } from "../../hooks/useItemMouse";
import type { CardMotionGate } from "../../hooks/useListMotion";
import { useReceivedGlow } from "../../hooks/useReceivedGlow";
import type { useSecretReveal } from "../../hooks/useSecretReveal";
import type { useShelfSelection } from "../../hooks/useShelfSelection";
import type { CardFlip } from "../../lib/cardFlip";
import { getSlotClass } from "../../lib/cardLayout";
import { cardTint } from "../../lib/cardTint";
import { sheetCount } from "../../lib/cardWear";
import { getItemPinboards } from "../../lib/itemActions";
import ShelfCard from "../cards/ShelfCard";

/** Shortcut keys of the first 10 items: index 0-8 → 1-9, index 9 → 0 */
const KEY_HINTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

interface CardSheetsProps {
  count: number;
  item: ClipboardItem;
}

/**
 * The sheets that peek out under an often used card, as if it lay on a small pile.
 */
const CardSheets: FC<CardSheetsProps> = (props) => {
  const { count, item } = props;

  return (
    <>
      {count > 1 && (
        <div
          aria-hidden="true"
          className="shelf-sheet shelf-sheet-low inset-x-5"
          style={{ "--card-tint": cardTint(item) } as CSSProperties}
        />
      )}
      {count > 0 && (
        <div
          aria-hidden="true"
          className="shelf-sheet inset-x-2.5"
          style={{ "--card-tint": cardTint(item) } as CSSProperties}
        />
      )}
    </>
  );
};

interface ListItemProps {
  actions: Pick<ReturnType<typeof useItemActions>, "paste">;
  customGroups: ClipboardGroupRecord[];
  /** The protection rules let the item be deleted. */
  deletable: boolean;
  /** The "paste as" format this card is turned to, or null. */
  flip: CardFlip | null;
  index: number;
  isHistoryJumpPending: () => boolean;
  /** The shelf is on screen and settled: a received card glows only then. */
  isShelfShown: boolean;
  item: ClipboardItem;
  menu: Pick<
    ReturnType<typeof useItemMenu>,
    "getMenuActions" | "getPasteAsIds"
  >;
  /** Whether list changes may move this card, from `useListMotion`. */
  motion: CardMotionGate;
  mouse: ReturnType<typeof useItemMouse>;
  /** When the shelf was last shown. */
  now: Date;
  /** Opacity of a card close to being deleted, else 1. */
  opacity: number;
  /** Turns a link's card to its QR code. */
  onShowQr: (item: ClipboardItem) => void;
  preview: Pick<
    ReturnType<typeof useClipboardPreviewController>,
    | "closePreview"
    | "handleItemPointerEnter"
    | "handleItemPointerLeave"
    | "handleItemPointerMove"
  >;
  /** The shelf masks sensitive cards. */
  redactSecrets: boolean;
  /** Tells the list the card's element, null when it goes; must be stable. */
  registerElement: (id: string, node: HTMLDivElement | null) => void;
  /** The one sensitive card held to read it. */
  secretReveal: ReturnType<typeof useSecretReveal>;
  selection: Pick<
    ReturnType<typeof useShelfSelection>,
    "firstVisibleIndex" | "isActiveIndex" | "isMultiSelected"
  >;
  timelineLabel?: string;
}

/**
 * One loaded item of the list: the card with its number hint, selection state and handlers. Mouse
 * presses and quick pastes are ignored while a "Show in History" jump is pending.
 *
 * What it hands to the memoized `ShelfCard` keeps its identity between renders.
 */
const ListItem: FC<ListItemProps> = (props) => {
  const {
    actions,
    customGroups,
    deletable,
    flip,
    index,
    isHistoryJumpPending,
    isShelfShown,
    item,
    menu,
    motion,
    mouse,
    now,
    onShowQr,
    opacity,
    preview,
    redactSecrets,
    registerElement,
    secretReveal,
    selection,
    timelineLabel,
  } = props;
  const cardMotionRef = useRef<HTMLDivElement>(null);
  const glowRef = useRef<HTMLDivElement>(null);
  const turnRef = useRef<HTMLDivElement>(null);
  const shownFlip = useCardTurn({ flip, isShelfShown, turnRef });
  const relativeIndex = index - selection.firstVisibleIndex;
  const hintKey =
    relativeIndex >= 0 && relativeIndex < 10
      ? KEY_HINTS[relativeIndex]
      : void 0;
  const pasteAsIds = menu.getPasteAsIds(item.id);

  useCardMotion({ cardRef: cardMotionRef, gate: motion, id: item.id, index });
  useReceivedGlow({ cardRef: cardMotionRef, glowRef, isShelfShown, item });

  const pinboards = useMemo(() => {
    return getItemPinboards(item, customGroups);
  }, [customGroups, item]);

  const rootRef = useCallback(
    (node: HTMLDivElement | null) => {
      registerElement(item.id, node);
    },
    [item.id, registerElement],
  );

  const getAvailableActions = useMemoizedFn(() => {
    return menu.getMenuActions(item, deletable);
  });

  const handlePointerEnter = useMemoizedFn(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      preview.handleItemPointerEnter(item, event);
    },
  );

  const handlePointerLeave = useMemoizedFn(() => {
    preview.handleItemPointerLeave();
  });

  const handlePointerMove = useMemoizedFn(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      preview.handleItemPointerMove(item, event);
    },
  );

  const handleMouseDown = useMemoizedFn(
    (event: ReactMouseEvent<HTMLDivElement>) => {
      if (isHistoryJumpPending()) return;

      mouse.handleItemMouseDown(item, index, event);
    },
  );

  const handleAuxClick = useMemoizedFn(
    (event: ReactMouseEvent<HTMLDivElement>) => {
      if (isHistoryJumpPending()) return;

      mouse.handleItemAuxClick(event);
    },
  );

  const handleDoubleClick = useMemoizedFn(() => {
    if (isHistoryJumpPending()) return;

    mouse.handleItemDoubleClick(item);
  });

  const handleQuickPaste = useMemoizedFn(() => {
    // The card is out of sight under the overview.
    if (shelfOverviewState.isOpen) return;

    if (isHistoryJumpPending()) return;

    actions.paste(item.id, false, "quickPaste");
  });

  const holdSecret = useMemoizedFn(() => {
    if (isHistoryJumpPending()) return;

    preview.closePreview("holdSecret");
    void secretReveal.reveal(item.id);
  });

  const showQr = useMemoizedFn(() => {
    if (isHistoryJumpPending()) return;

    preview.closePreview("showQr");
    onShowQr(item);
  });

  const { revealed } = secretReveal;
  const isActive = selection.isActiveIndex(index, item.id);
  const isSecret = item.isSensitive && redactSecrets;
  const isDrifting = isShelfShown && isActive;
  const secretText = revealed?.itemId === item.id ? revealed.text : null;
  const secret = useMemo(() => {
    return isSecret
      ? { isDrifting, onHold: holdSecret, text: secretText }
      : null;
  }, [holdSecret, isDrifting, isSecret, secretText]);

  return (
    <div className={getSlotClass(index)}>
      {timelineLabel && (
        <span
          aria-hidden="true"
          className={cn(
            "pointer-events-none absolute top-1.5 whitespace-nowrap font-semibold text-ant-secondary text-xs leading-4",
            { "left-1": index !== 0, "left-6": index === 0 },
          )}
        >
          {timelineLabel}
        </span>
      )}
      <div className="relative size-full" ref={cardMotionRef}>
        <div
          className="relative size-full transition-opacity duration-$motion-move motion-reduce:transition-none"
          ref={turnRef}
          // The highlighted card is always easy to read.
          style={{ opacity: isActive ? 1 : opacity }}
        >
          <CardSheets count={sheetCount(item.useCount)} item={item} />
          <ShelfCard
            flip={shownFlip}
            getAvailableActions={getAvailableActions}
            hintKey={hintKey}
            isMultiSelected={selection.isMultiSelected(item.id)}
            isSelected={isActive}
            item={item}
            now={now}
            onAuxClick={handleAuxClick}
            onDoubleClick={handleDoubleClick}
            onMouseDown={handleMouseDown}
            onPointerEnter={handlePointerEnter}
            onPointerLeave={handlePointerLeave}
            onPointerMove={handlePointerMove}
            onQuickPaste={hintKey ? handleQuickPaste : void 0}
            onShowQr={secret ? void 0 : showQr}
            pasteAsIds={pasteAsIds}
            pinboards={pinboards}
            rootRef={rootRef}
            secret={secret}
          />
        </div>
        {item.sourceDeviceId && (
          // Next to the card, not in it: the card clips its own shadow. Never coral (selection).
          <div
            aria-hidden="true"
            className="shelf-received-glow pointer-events-none absolute inset-0 rounded-4 opacity-0"
            ref={glowRef}
            style={{ "--card-tint": cardTint(item) } as CSSProperties}
          />
        )}
      </div>
    </div>
  );
};

export default ListItem;
