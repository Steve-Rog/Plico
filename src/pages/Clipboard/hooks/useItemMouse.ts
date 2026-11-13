import type { MouseEvent as ReactMouseEvent } from "react";
import type { ClipboardItem } from "@/types/clipboard";
import type { AutoPaste, MiddleClickAction } from "@/types/settings";
import { isMac } from "@/utils/is";
import type { useItemActions } from "./useItemActions";
import type { useShelfSelection } from "./useShelfSelection";

interface UseItemMouseOptions {
  actions: Pick<ReturnType<typeof useItemActions>, "copy" | "paste">;
  autoPaste: AutoPaste;
  closePreview: (reason: string) => void;
  isModifierPressed: boolean;
  isShiftPressed: boolean;
  middleClick: MiddleClickAction;
  selection: Pick<
    ReturnType<typeof useShelfSelection>,
    | "clearMultiSelection"
    | "selectRangeTo"
    | "setSelectedId"
    | "toggleMultiSelected"
  >;
}

/**
 * Mouse on a card: click selects (⌘/Ctrl+click toggles, Shift+click selects a range), and the
 * "auto paste" and "middle click" preferences decide whether a click also pastes or copies.
 */
export const useItemMouse = (options: UseItemMouseOptions) => {
  const {
    actions,
    autoPaste,
    closePreview,
    isModifierPressed,
    isShiftPressed,
    middleClick,
    selection,
  } = options;

  /**
   * Middle click: selects the card and pastes or copies it, as the "middle click" preference says.
   */
  const handleMiddleClick = (item: ClipboardItem) => {
    if (middleClick === "singleClickPaste") {
      selection.setSelectedId(item.id);
      actions.paste(item.id, false, "middleClickPaste");
      return;
    }

    if (middleClick === "singleClickPastePlain") {
      selection.setSelectedId(item.id);
      actions.paste(item.id, true, "middleClickPastePlain");
      return;
    }

    if (middleClick === "singleClickCopy") {
      selection.setSelectedId(item.id);
      actions.copy(item.id, false, "middleClickCopy", true);
      return;
    }

    if (middleClick === "singleClickCopyPlain") {
      selection.setSelectedId(item.id);
      actions.copy(item.id, true, "middleClickCopyPlain", true);
    }
  };

  /**
   * Mouse down on a card: ⌘/Ctrl+click toggles it in the multi-selection, Shift+click selects the
   * range to it, a middle click runs its preference, a plain click selects it alone and may paste
   * or copy it ("auto paste" preference).
   */
  const handleItemMouseDown = (
    item: ClipboardItem,
    index: number,
    event: ReactMouseEvent<HTMLDivElement>,
  ) => {
    // The shelf is not focusable on Windows, so the mouse event carries no modifiers: also use the
    // Ctrl/Shift state reported by the keyboard hook.
    const modifier = isMac ? event.metaKey : event.ctrlKey || isModifierPressed;
    const shift = event.shiftKey || isShiftPressed;
    if (event.button === 0 && (modifier || shift)) {
      event.preventDefault();
      closePreview("multiSelect");

      if (shift) {
        selection.selectRangeTo(index, item.id);
      } else {
        selection.toggleMultiSelected(item.id);
      }

      return;
    }

    if (event.button !== 0) {
      if (event.button !== 1) return;

      event.preventDefault();
      handleMiddleClick(item);

      return;
    }

    // A plain click goes back to a single selection, as in Paste.
    selection.clearMultiSelection();
    selection.setSelectedId(item.id);

    if (autoPaste === "singleClickPaste") {
      actions.paste(item.id, false, "singleClickPaste");
      return;
    }

    if (autoPaste === "singleClickCopy") {
      actions.copy(item.id, false, "singleClickCopy", true);
    }
  };

  /**
   * Stops the browser's own middle-click action (autoscroll) on cards.
   */
  const handleItemAuxClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (event.button !== 1) return;

    event.preventDefault();
  };

  const handleItemDoubleClick = (item: ClipboardItem) => {
    if (autoPaste === "doubleClickPaste") {
      actions.paste(item.id, false, "doubleClickPaste");
      return;
    }

    if (autoPaste === "doubleClickCopy") {
      actions.copy(item.id, false, "doubleClickCopy", true);
    }
  };

  return { handleItemAuxClick, handleItemDoubleClick, handleItemMouseDown };
};
