import {
  type FC,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
  type Ref,
  useRef,
} from "react";
import type { ClipboardGroupRecord, ClipboardItem } from "@/types/clipboard";
import { useCardMotion } from "../../hooks/useCardMotion";
import type { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import type { useItemActions } from "../../hooks/useItemActions";
import type { useItemMenu } from "../../hooks/useItemMenu";
import type { useItemMouse } from "../../hooks/useItemMouse";
import type { CardMotionGate } from "../../hooks/useListMotion";
import type { useShelfSelection } from "../../hooks/useShelfSelection";
import { getSlotClass } from "../../lib/cardLayout";
import { getItemPinboards } from "../../lib/itemActions";
import ShelfCard from "../cards/ShelfCard";

/** Shortcut keys of the first 10 items: index 0-8 → 1-9, index 9 → 0 */
const KEY_HINTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

interface ListItemProps {
  actions: Pick<ReturnType<typeof useItemActions>, "paste">;
  customGroups: ClipboardGroupRecord[];
  /** The protection rules let the item be deleted. */
  deletable: boolean;
  index: number;
  isHistoryJumpPending: () => boolean;
  item: ClipboardItem;
  menu: Pick<
    ReturnType<typeof useItemMenu>,
    "getMenuActions" | "getPasteAsIds"
  >;
  /** Whether list changes may move this card, from `useListMotion`. */
  motion: CardMotionGate;
  mouse: ReturnType<typeof useItemMouse>;
  preview: Pick<
    ReturnType<typeof useClipboardPreviewController>,
    | "handleItemPointerEnter"
    | "handleItemPointerLeave"
    | "handleItemPointerMove"
  >;
  rootRef: Ref<HTMLDivElement>;
  selection: Pick<
    ReturnType<typeof useShelfSelection>,
    "firstVisibleIndex" | "isActiveIndex" | "isMultiSelected"
  >;
}

/**
 * One loaded item of the list: the card with its number hint, selection state and handlers. Mouse
 * presses and quick pastes are ignored while a "Show in History" jump is pending.
 */
const ListItem: FC<ListItemProps> = (props) => {
  const {
    actions,
    customGroups,
    deletable,
    index,
    isHistoryJumpPending,
    item,
    menu,
    motion,
    mouse,
    preview,
    rootRef,
    selection,
  } = props;
  const slotRef = useRef<HTMLDivElement>(null);
  const relativeIndex = index - selection.firstVisibleIndex;
  const hintKey =
    relativeIndex >= 0 && relativeIndex < 10
      ? KEY_HINTS[relativeIndex]
      : void 0;
  const availableActions = menu.getMenuActions(item, deletable);
  const pasteAsIds = menu.getPasteAsIds(item.id);

  useCardMotion({ gate: motion, id: item.id, index, slotRef });

  const handlePointerEnter = (event: ReactPointerEvent<HTMLDivElement>) => {
    preview.handleItemPointerEnter(item, event);
  };

  const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    preview.handleItemPointerMove(item, event);
  };

  const handleMouseDown = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (isHistoryJumpPending()) return;

    mouse.handleItemMouseDown(item, index, event);
  };

  const handleAuxClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (isHistoryJumpPending()) return;

    mouse.handleItemAuxClick(event);
  };

  const handleDoubleClick = () => {
    if (isHistoryJumpPending()) return;

    mouse.handleItemDoubleClick(item);
  };

  const handleQuickPaste = () => {
    if (isHistoryJumpPending()) return;

    actions.paste(item.id, false, "quickPaste");
  };

  return (
    <div className={getSlotClass(index)} ref={slotRef}>
      <ShelfCard
        availableActions={availableActions}
        hintKey={hintKey}
        isMultiSelected={selection.isMultiSelected(item.id)}
        isSelected={selection.isActiveIndex(index, item.id)}
        item={item}
        onAuxClick={handleAuxClick}
        onDoubleClick={handleDoubleClick}
        onMouseDown={handleMouseDown}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={preview.handleItemPointerLeave}
        onPointerMove={handlePointerMove}
        onQuickPaste={hintKey ? handleQuickPaste : void 0}
        pasteAsIds={pasteAsIds}
        pinboards={getItemPinboards(item, customGroups)}
        rootRef={rootRef}
      />
    </div>
  );
};

export default ListItem;
