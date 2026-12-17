import type {
  FC,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  Ref,
} from "react";
import type { ItemActionLabels } from "@/constants/itemActions";
import type { ClipboardGroupRecord, ClipboardItem } from "@/types/clipboard";
import type { ItemAction } from "@/types/settings";
import { cn } from "@/utils/cn";
import type { useClipboardPreviewController } from "../../hooks/useClipboardPreviewController";
import type { useItemActions } from "../../hooks/useItemActions";
import type { useItemMenu } from "../../hooks/useItemMenu";
import type { useItemMouse } from "../../hooks/useItemMouse";
import type { useShelfSelection } from "../../hooks/useShelfSelection";
import { getAllowedItemActions, getItemPinboards } from "../../lib/itemActions";
import ClipboardCard from "../cards/ClipboardCard";
import ShelfCard from "../cards/ShelfCard";

/** Shortcut keys of the first 10 items: index 0-8 → 1-9, index 9 → 0 */
const KEY_HINTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

interface ListItemProps {
  actions: Pick<
    ReturnType<typeof useItemActions>,
    "openLink" | "paste" | "runQuickAction"
  >;
  customGroups: ClipboardGroupRecord[];
  /** The protection rules let the item be deleted. */
  deletable: boolean;
  index: number;
  isHistoryJumpPending: () => boolean;
  isModifierPressed: boolean;
  isShelf: boolean;
  item: ClipboardItem;
  menu: Pick<
    ReturnType<typeof useItemMenu>,
    "getMenuActions" | "getPasteAsIds"
  >;
  mouse: ReturnType<typeof useItemMouse>;
  preview: Pick<
    ReturnType<typeof useClipboardPreviewController>,
    | "handleItemPointerEnter"
    | "handleItemPointerLeave"
    | "handleItemPointerMove"
  >;
  quickActionLabels: ItemActionLabels;
  /** The hover quick actions chosen in Preferences, before the protection rules. */
  quickActions: readonly ItemAction[];
  rootRef: Ref<HTMLDivElement>;
  selection: Pick<
    ReturnType<typeof useShelfSelection>,
    "firstVisibleIndex" | "isActiveIndex" | "isMultiSelected"
  >;
  showOriginalOnHover: boolean;
}

/**
 * One loaded row of the list: the card of the current layout (shelf or vertical) with its number
 * hint, selection state and handlers. Mouse presses, quick pastes and quick actions are ignored
 * while a "Show in History" jump is pending.
 */
const ListItem: FC<ListItemProps> = (props) => {
  const {
    actions,
    customGroups,
    deletable,
    index,
    isHistoryJumpPending,
    isModifierPressed,
    isShelf,
    item,
    menu,
    mouse,
    preview,
    quickActionLabels,
    quickActions,
    rootRef,
    selection,
    showOriginalOnHover,
  } = props;
  const relativeIndex = index - selection.firstVisibleIndex;
  const hintKey =
    relativeIndex >= 0 && relativeIndex < 10
      ? KEY_HINTS[relativeIndex]
      : void 0;
  const availableActions = menu.getMenuActions(item, deletable);
  const pasteAsIds = menu.getPasteAsIds(item.id);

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
        isSelected={selection.isActiveIndex(index, item.id)}
        item={item}
        onAuxClick={handleAuxClick}
        onDoubleClick={handleDoubleClick}
        onMouseDown={handleMouseDown}
        onOpenLink={handleOpenLink}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={preview.handleItemPointerLeave}
        onPointerMove={handlePointerMove}
        onQuickAction={handleQuickAction}
        onQuickPaste={hintKey ? handleQuickPaste : void 0}
        pasteAsIds={pasteAsIds}
        quickActionLabels={quickActionLabels}
        quickActions={getAllowedItemActions(quickActions, deletable)}
        rootRef={rootRef}
        showOriginalOnHover={showOriginalOnHover}
      />
    </div>
  );
};

export default ListItem;
