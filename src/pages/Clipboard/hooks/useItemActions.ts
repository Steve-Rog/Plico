import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addToPasteStack,
  copyClipboardItemText,
  deleteClipboardItem,
  editClipboardImage,
  getMenuPasteAsIds,
  openClipboardItemLink,
  openTextEditor,
  pasteClipboardItem,
  pasteClipboardItems,
  pasteClipboardItemsAs,
  revealClipboardItem,
  saveClipboardImageToFile,
  toggleClipboardItemFavorite,
  toggleClipboardItemGroup,
  toggleClipboardItemPinned,
  writeToClipboard,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import type {
  ClipboardAction,
  ClipboardItem,
  PasteFormat,
} from "@/types/clipboard";
import type { TauriEventPayload } from "@/types/events";
import type { ItemAction } from "@/types/settings";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { getMessageApi } from "@/utils/feedback";
import { getPasteFormat } from "../lib/itemActions";
import type { PreviewSession } from "./previewController";
import { useSendToDevice } from "./useSendToDevice";

interface UseItemActionsOptions {
  canDeleteItem: (item: ClipboardItem) => boolean;
  closePreview: (reason: string) => void;
  findItemById: (id: string) => ClipboardItem | null;
  /** The open pinboard, if any: an item taken out of it leaves the list. */
  groupId: string | null;
  /** Whether the favorites view is open: an unfavorited item leaves the list. */
  inFavoriteRange: boolean;
  /** The multi-selection in paste order; "add to Paste Stack" on one of them adds them all. */
  multiIds: string[];
  onItemRemoved: (id: string) => void;
  patchItemById: (id: string, patch: Partial<ClipboardItem>) => void;
  previewSession: PreviewSession | null;
  reloadCurrentRange: () => void;
  removeItemById: (id: string) => void;
  selectAfterDelete: (id: string) => void;
  showInHistory: (id: string) => void;
}

/**
 * Everything the list can do to an item, whatever asked for it: the Rust context menu, the hover
 * quick actions, the shelf shortcuts and the mouse.
 *
 * Preview rule kept from the original handlers: a paste always closes the preview; copy, open,
 * reveal and save close it only when it shows that item, unless the caller asks to close it
 * anyway. Delete / favorite / pin / note / pinboard commands do not broadcast
 * `clipboard://updated`, so the local mirror is changed in place, keeping scroll and selection.
 */
export const useItemActions = (options: UseItemActionsOptions) => {
  const {
    canDeleteItem,
    closePreview,
    findItemById,
    groupId,
    inFavoriteRange,
    multiIds,
    onItemRemoved,
    patchItemById,
    previewSession,
    reloadCurrentRange,
    removeItemById,
    selectAfterDelete,
    showInHistory,
  } = options;
  const { t } = useTranslation("clipboard");
  const [noteTarget, setNoteTarget] = useState<ClipboardItem | null>(null);
  const openingImageEditor = useRef(false);
  const { openDevices, sendToDevice } = useSendToDevice();

  /**
   * Closes the preview when it shows this item, so it does not cover what the action opens.
   */
  const closePreviewOf = (id: string, reason: string) => {
    if (previewSession?.itemId === id) closePreview(reason);
  };

  const removeItem = (id: string) => {
    removeItemById(id);
    onItemRemoved(id);
  };

  /**
   * After a favorite toggle: in the favorites view an unfavorited item leaves the list at once;
   * elsewhere only the flag changes.
   */
  const applyFavorite = (id: string, isFavorite: boolean) => {
    if (inFavoriteRange && !isFavorite) {
      removeItem(id);
      return;
    }

    patchItemById(id, { isFavorite });
  };

  const paste = (id: string, plain: boolean, reason: string) => {
    closePreview(reason);

    return pasteClipboardItem(id, plain);
  };

  /**
   * "Paste as…" from the menu of `id`: converts the multi-selection the menu was opened for, or
   * the item alone.
   */
  const pasteAs = (id: string, format: PasteFormat) => {
    closePreview("pasteAs");

    return pasteClipboardItemsAs(getMenuPasteAsIds(id), format);
  };

  const pasteMany = (ids: string[], plain: boolean) => {
    closePreview("multiPaste");

    return pasteClipboardItems(ids, plain);
  };

  /**
   * Copies the item. `closeAny` closes whatever preview is open (mouse copy); otherwise only a
   * preview of this item closes.
   */
  const copy = (
    id: string,
    plain: boolean,
    reason: string,
    closeAny = false,
  ) => {
    if (closeAny) closePreview(reason);
    else closePreviewOf(id, reason);

    return writeToClipboard(id, plain);
  };

  /**
   * Copies the text recognized in an image item; closes a preview of this item.
   */
  const copyText = (id: string, reason: string) => {
    closePreviewOf(id, reason);

    return copyClipboardItemText(id);
  };

  /**
   * Opens the item's link, or a mail to its address with `mailto`. `closeAny` closes whatever
   * preview is open (the vertical list's link click); otherwise only a preview of this item closes.
   */
  const openLink = (
    id: string,
    mailto: boolean,
    reason: string,
    closeAny = false,
  ) => {
    if (closeAny) closePreview(reason);
    else closePreviewOf(id, reason);

    return openClipboardItemLink(id, mailto);
  };

  const reveal = (id: string, reason: string) => {
    closePreviewOf(id, reason);

    return revealClipboardItem(id);
  };

  const saveImage = (id: string, reason: string) => {
    closePreviewOf(id, reason);

    return saveClipboardImageToFile(id);
  };

  /**
   * Runs "open" from the actions the backend declares for the item: link / email / reveal file
   * share Cmd/Ctrl+O.
   */
  const open = async (item: ClipboardItem, action: ClipboardAction) => {
    switch (action) {
      case "openLink":
        await openLink(item.id, false, "shortcutOpen");
        return;
      case "sendEmail":
        await openLink(item.id, true, "shortcutOpen");
        return;
      case "revealInFinder":
      case "revealInExplorer":
        await reveal(item.id, "shortcutOpen");
        return;
      default:
        return;
    }
  };

  /**
   * Favorite toggle: the next state comes from the item's isFavorite, and the real state from Rust
   * goes through `applyFavorite` (removed in the favorites view when unfavorited).
   */
  const toggleFavorite = async (id: string) => {
    const current = findItemById(id);

    if (!current) return;

    const next = await toggleClipboardItemFavorite(id, !current.isFavorite);

    applyFavorite(id, next);
  };

  /**
   * Toggles pinned; pinning changes the order, so the current range is reloaded to keep trusting
   * the backend order.
   */
  const togglePinned = async (id: string) => {
    const current = findItemById(id);

    if (!current) return;

    const next = await toggleClipboardItemPinned(id, !current.isPinned);

    patchItemById(id, { isPinned: next });
    reloadCurrentRange();
  };

  /**
   * Delete: reuses the confirmation built into `deleteClipboardItem`, and syncs the local mirror
   * only when the user confirmed and Rust deleted it. Protected items are refused here.
   */
  const remove = async (id: string) => {
    const target = findItemById(id);

    if (!target || !canDeleteItem(target)) return;

    closePreviewOf(id, "delete");

    const deleted = await deleteClipboardItem(id, {
      inFavoriteView: inFavoriteRange,
      isFavorite: target.isFavorite,
      isPinned: target.isPinned,
    });

    if (!deleted) return;

    selectAfterDelete(id);
    removeItem(id);
  };

  /**
   * Toggles the item's membership of a pinboard (an item can be in several); in that pinboard's
   * view an item taken out leaves the list.
   */
  const moveToGroup = async (
    item: ClipboardItem,
    targetGroupId: string,
    quiet = false,
  ) => {
    closePreviewOf(item.id, "moveToGroup");

    const member = await toggleClipboardItemGroup(item.id, targetGroupId, {
      quiet,
    });

    if (!member && groupId === targetGroupId) {
      removeItem(item.id);
      return;
    }

    const nextIds = new Set(getItemGroupIds(item));
    if (member) nextIds.add(targetGroupId);
    else nextIds.delete(targetGroupId);

    patchItemById(item.id, { groupIds: [...nextIds].join(",") || void 0 });
  };

  /**
   * Adds the item to the Paste Stack (starting one if none runs); with a multi-selection that
   * includes it, the whole selection in its paste order. The panel shows the result, so no toast.
   */
  const addToStack = async (id: string) => {
    const ids = multiIds.includes(id) ? multiIds : [id];

    try {
      await addToPasteStack(ids);
    } catch {
      // `call` already reported the reason.
    }
  };

  /**
   * Opens the item's note editor; if the item is being previewed, the preview closes first so
   * the windows do not cover each other.
   */
  const openNote = (item: ClipboardItem, reason: string) => {
    closePreviewOf(item.id, reason);

    setNoteTarget(item);
  };

  const closeNote = () => {
    setNoteTarget(null);
  };

  /**
   * Syncs the local mirror after a note is saved; the backend may also favorite it (autoFavorite),
   * so that is copied too.
   */
  const handleNoteSaved = (
    id: string,
    note: string | null,
    autoFavorited: boolean,
  ) => {
    patchItemById(id, autoFavorited ? { isFavorite: true, note } : { note });
  };

  /**
   * Opens the editor supported by the selected card, closing any shelf preview first.
   */
  const editItem = async (item: ClipboardItem, reason: string) => {
    const canEditImage = item.availableActions?.includes("editImage");
    if (!canEditImage && !item.availableActions?.includes("editText")) return;
    if (canEditImage && openingImageEditor.current) return;
    if (previewSession) closePreview(reason);

    try {
      if (canEditImage) {
        openingImageEditor.current = true;
        await editClipboardImage(item.id);
        return;
      }

      await openTextEditor(item.id);
    } catch {
      // `call` already reported the reason.
    } finally {
      if (canEditImage) openingImageEditor.current = false;
    }
  };

  /**
   * The editor window saved a text: patch the card in place and confirm the save here, where the
   * user sees it (the editor window closes right after).
   */
  const handleTextEdited = (event: { payload: ClipboardItem }) => {
    const updated = event.payload;

    patchItemById(updated.id, updated);
    getMessageApi().success(t("commands:messages.textSaved"));
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_TEXT_EDITED, handleTextEdited);

  /**
   * Text was recognized in an image in the background: the card gains "copy text" in place,
   * without reloading the list.
   */
  const handleOcrUpdated = (event: {
    payload: TauriEventPayload<typeof TAURI_EVENT.CLIPBOARD_OCR_UPDATED>;
  }) => {
    const { availableActions, id } = event.payload;

    patchItemById(id, { availableActions });
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_OCR_UPDATED, handleOcrUpdated);

  /**
   * Rust context-menu click: `{ action, itemId, groupId?, device? }`.
   */
  const handleMenuAction = (event: {
    payload: TauriEventPayload<typeof TAURI_EVENT.CLIPBOARD_MENU_ACTION>;
  }) => {
    const { action, device, groupId: targetGroupId, itemId } = event.payload;
    if (action === "showInHistory") {
      showInHistory(itemId);
      return;
    }

    if (action === "addDevice") {
      void openDevices();
      return;
    }

    // Rust reads the card again: it can be sent even if the list reloaded without it.
    if (action === "sendTo") {
      if (device) void sendToDevice(itemId, device);
      return;
    }

    // A multi-selection's menu may come from a card the list has not loaded (⌘ / Ctrl+A).
    const format = getPasteFormat(action);
    if (format) {
      void pasteAs(itemId, format);
      return;
    }

    const target = findItemById(itemId);

    if (!target) return;

    switch (action) {
      case "paste":
        paste(target.id, false, "paste");
        return;
      case "pasteAsPlainText":
      case "pasteAsPath":
        paste(target.id, true, "pastePlain");
        return;
      case "copy":
        copy(target.id, false, "copy");
        return;
      case "copyText":
        void copyText(target.id, "copyText");
        return;
      case "saveImage":
        saveImage(target.id, "saveImage");
        return;
      case "openLink":
        openLink(target.id, false, "openLink");
        return;
      case "sendEmail":
        openLink(target.id, true, "sendEmail");
        return;
      case "revealInFinder":
      case "revealInExplorer":
        reveal(target.id, "reveal");
        return;
      case "toggleFavorite":
        toggleFavorite(target.id);
        return;
      case "togglePinned":
        togglePinned(target.id);
        return;
      case "moveToGroup":
        if (!targetGroupId) return;

        void moveToGroup(target, targetGroupId);
        return;
      case "editImage":
      case "editText":
        void editItem(target, action);
        return;
      case "editNote":
        openNote(target, "editNote");
        return;
      case "addToPasteStack":
        void addToStack(target.id);
        return;
      case "delete":
        remove(target.id);
        return;
    }
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_MENU_ACTION, handleMenuAction);

  /**
   * A hover quick-action button of a card (vertical list).
   */
  const runQuickAction = async (item: ClipboardItem, action: ItemAction) => {
    switch (action) {
      case "paste":
        await paste(item.id, false, "quickPaste");
        return;
      case "pastePlain":
        await paste(item.id, true, "quickPastePlain");
        return;
      case "pastePath":
        await paste(item.id, true, "quickPastePath");
        return;
      case "copy":
        await copy(item.id, false, "quickCopy");
        return;
      case "copyPlain":
        await copy(item.id, true, "quickCopyPlain");
        return;
      case "openLink":
        await openLink(item.id, false, "quickOpenLink");
        return;
      case "sendEmail":
        await openLink(item.id, true, "quickSendEmail");
        return;
      case "reveal":
        await reveal(item.id, "quickReveal");
        return;
      case "note":
        openNote(item, "editNote");
        return;
      case "pinItem":
        await togglePinned(item.id);
        return;
      case "star":
        await toggleFavorite(item.id);
        return;
      case "delete":
        await remove(item.id);
        return;
    }
  };

  return {
    applyFavorite,
    closeNote,
    copy,
    editItem,
    handleNoteSaved,
    moveToGroup,
    noteTarget,
    open,
    openLink,
    openNote,
    paste,
    pasteMany,
    remove,
    runQuickAction,
    toggleFavorite,
    togglePinned,
  };
};
