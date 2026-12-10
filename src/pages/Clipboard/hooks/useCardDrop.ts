import { useEventListener } from "ahooks";
import { useTranslation } from "react-i18next";
import { toggleClipboardItemFavorite } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import type { ClipboardGroupRecord, ClipboardItem } from "@/types/clipboard";
import type { DragEndedPayload } from "@/types/events";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { getMessageApi } from "@/utils/feedback";
import { isWin } from "@/utils/is";
import {
  CARD_DROPPED_EVENT,
  type CardDroppedDetail,
  type DropTarget,
  findDropTarget,
} from "../dropTarget";

interface UseCardDropOptions {
  applyFavorite: (id: string, isFavorite: boolean) => void;
  customGroups: ClipboardGroupRecord[];
  findItemById: (id: string) => ClipboardItem | null;
  moveToGroup: (
    item: ClipboardItem,
    groupId: string,
    quiet?: boolean,
  ) => Promise<void>;
}

/**
 * A card dragged onto the shelf's own tab bar: on a pinboard tab it joins that pinboard, on
 * Preferiti it becomes a favorite; dropping it where it already belongs only says so.
 *
 * macOS gets the drop position from Rust (`drag-out://ended`); on Windows the tabs see the drop
 * themselves and report it with `CARD_DROPPED_EVENT`.
 */
export const useCardDrop = (options: UseCardDropOptions) => {
  const { applyFavorite, customGroups, findItemById, moveToGroup } = options;
  const { t } = useTranslation("clipboard");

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

  /**
   * macOS: the drag ended somewhere; act only when it ended on a drop target of this window.
   */
  const handleDragEnded = async (payload: DragEndedPayload) => {
    if (!payload.inside) return;

    const target = findDropTarget(payload.x, payload.y);
    if (!target) return;

    await applyCardDrop(payload.itemId, target);
  };

  useTauriListen(TAURI_EVENT.DRAG_OUT_ENDED, (event) => {
    if (isWin) return;

    void handleDragEnded(event.payload);
  });

  useEventListener(CARD_DROPPED_EVENT, (event: Event) => {
    const { detail } = event as CustomEvent<CardDroppedDetail>;

    void applyCardDrop(detail.itemId, detail.target);
  });
};
