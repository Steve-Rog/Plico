/**
 * History items, source apps and pinboards: list, copy / paste, edit, delete, drag.
 */

import { invoke } from "@tauri-apps/api/core";
import { UNDO_DELETE_KEYS } from "@/constants/clipboardShortcuts";
import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import { settingsState } from "@/stores/settings";
import { registerShelfDialog } from "@/stores/shelfDialog";
import type {
  ClipboardApp,
  ClipboardGroupInput,
  ClipboardGroupRecord,
  ClipboardItem,
  ClipboardItemPage,
  ClipboardItemQuery,
  HistoryItemLocation,
  PasteFormat,
  PasteFormatChoice,
  UpdateNoteResult,
} from "@/types/clipboard";
import { getMessageApi, getModalApi } from "@/utils/feedback";
import { log } from "@/utils/log";
import { formatRecordedShortcut } from "@/utils/shortcut";
import { confirmClearClipboardItems } from "./confirmClearClipboardItems";
import { call, toAppError } from "./core";

/**
 * Apps that have items in the history, newest use first; feeds the app filter chip.
 */
export const listHistoryApps = () => {
  return call<ClipboardApp[]>(
    TAURI_COMMAND.LIST_HISTORY_APPS,
    "commands:labels.loadApps",
  );
};

/**
 * Apps that can be filtered: the ones known to the DB plus the running apps.
 */
export const listAllApps = () => {
  return call<ClipboardApp[]>(
    TAURI_COMMAND.LIST_ALL_APPS,
    "commands:labels.loadApps",
  );
};

/**
 * Adds a source app by hand and returns the stored app.
 */
export const addClipboardAppFromPath = (path: string) => {
  return call<ClipboardApp>(
    TAURI_COMMAND.ADD_CLIPBOARD_APP_FROM_PATH,
    "commands:labels.addApp",
    { path },
  );
};

/**
 * Deletes source apps no history item refers to and returns the deleted ids.
 */
export const deleteUnreferencedClipboardApps = (ids: string[]) => {
  return call<string[]>(
    TAURI_COMMAND.DELETE_UNREFERENCED_CLIPBOARD_APPS,
    "commands:labels.deleteApps",
    { ids },
  );
};

/**
 * List query; returns the page + total + `hasMore`.
 */
export const listClipboardItems = (query: ClipboardItemQuery) => {
  return call<ClipboardItemPage>(
    TAURI_COMMAND.LIST_CLIPBOARD_ITEMS,
    "commands:labels.loadClipboardList",
    { query },
  );
};

/** Navigation owns feedback so stale responses cannot show an error in the next view. */
export const locateClipboardHistoryItem = (id: string) => {
  return invoke<HistoryItemLocation | null>(
    TAURI_COMMAND.LOCATE_CLIPBOARD_HISTORY_ITEM,
    { id },
  );
};

/**
 * The ids of the first `limit` items of the same list view, in list order (⌘ / Ctrl+A). Rust caps
 * the count at 500.
 */
export const listClipboardItemIds = (query: ClipboardItemQuery) => {
  return call<string[]>(
    TAURI_COMMAND.LIST_CLIPBOARD_ITEM_IDS,
    "commands:labels.selectAllItems",
    { query },
  );
};

/**
 * Makes the missing thumbnail of a listed image card; resolves with its path, or `null` when it
 * cannot be made. No toast on failure: a background fill-in for a card, only logged.
 */
export const ensureImageThumbnail = async (id: string) => {
  try {
    return await invoke<string | null>(TAURI_COMMAND.ENSURE_IMAGE_THUMBNAIL, {
      id,
    });
  } catch (error) {
    log.warn("ensure image thumbnail failed", toAppError(error));

    return null;
  }
};

/**
 * Lists the custom pinboards; callers decide whether to filter hidden ones.
 */
export const listClipboardGroups = () => {
  return call<ClipboardGroupRecord[]>(
    TAURI_COMMAND.LIST_CLIPBOARD_GROUPS,
    "commands:labels.loadClipboardGroups",
  );
};

/**
 * Creates a custom pinboard.
 */
export const createClipboardGroup = async (input: ClipboardGroupInput) => {
  const group = await call<ClipboardGroupRecord>(
    TAURI_COMMAND.CREATE_CLIPBOARD_GROUP,
    "commands:labels.saveClipboardGroup",
    { input },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupSaved"));

  return group;
};

/**
 * Updates a custom pinboard.
 */
export const updateClipboardGroup = async (
  id: string,
  input: ClipboardGroupInput,
) => {
  await call<void>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_GROUP,
    "commands:labels.saveClipboardGroup",
    { id, input },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupSaved"));
};

/**
 * Saves the order of the custom pinboards and which ones the shelf shows.
 */
export const updateClipboardGroupsLayout = async (
  order: string[],
  visibleIds: string[],
) => {
  await call<void>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_GROUPS_LAYOUT,
    "commands:labels.saveClipboardGroupsLayout",
    { input: { order, visibleIds } },
  );

  getMessageApi().success(
    i18n.t("commands:messages.clipboardGroupsLayoutSaved"),
  );
};

/**
 * Deletes a custom pinboard.
 */
export const deleteClipboardGroup = async (id: string) => {
  await call<void>(
    TAURI_COMMAND.DELETE_CLIPBOARD_GROUP,
    "commands:labels.deleteClipboardGroup",
    { id },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupDeleted"));
};

/** Set `quiet` when the caller shows its own confirmation message. */
interface QuietOption {
  quiet?: boolean;
}

/**
 * Adds the item to a pinboard or removes it (an item can be in several pinboards).
 * Returns whether the item is in the pinboard afterwards.
 */
export const toggleClipboardItemGroup = async (
  id: string,
  groupId: string,
  options?: QuietOption,
) => {
  const member = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_GROUP,
    "commands:labels.toggleItemGroup",
    { groupId, id },
  );

  if (!options?.quiet) {
    getMessageApi().success(
      i18n.t(
        member
          ? "commands:messages.itemAddedToGroup"
          : "commands:messages.itemRemovedFromGroup",
      ),
    );
  }

  return member;
};

/**
 * Reads the SVG file picked in the Tauri dialog.
 */
export const importClipboardGroupSvg = (path: string) => {
  return call<string>(
    TAURI_COMMAND.IMPORT_CLIPBOARD_GROUP_SVG,
    "commands:labels.importClipboardGroupSvg",
    { path },
  );
};

/**
 * Opens an item's URL: with `mailto = true` Rust adds `mailto:`.
 * For the context menu's "open link / send email".
 */
export const openClipboardItemLink = (id: string, mailto: boolean) => {
  return call<void>(
    TAURI_COMMAND.OPEN_CLIPBOARD_ITEM_LINK,
    "commands:labels.openLink",
    {
      id,
      mailto,
    },
  );
};

/**
 * Opens a ticket (`SK-2342`) at the Jira / Linear address in the settings.
 */
export const openTicket = (ticket: string) => {
  return call<void>(TAURI_COMMAND.OPEN_TICKET, "commands:labels.openTicket", {
    ticket,
  });
};

/**
 * Shows the item's file in the system file manager; Rust picks the path by kind (files: the
 * first, text: the content).
 */
export const revealClipboardItem = (id: string) => {
  return call<void>(
    TAURI_COMMAND.REVEAL_CLIPBOARD_ITEM,
    "commands:labels.reveal",
    { id },
  );
};

/**
 * Saves an image history item as a PNG file; returns `null` without a success toast when the
 * user cancels.
 */
export const saveClipboardImageToFile = async (id: string) => {
  const path = await call<string | null>(
    TAURI_COMMAND.SAVE_CLIPBOARD_IMAGE_TO_FILE,
    "commands:labels.saveImage",
    { id },
  );

  if (path !== null) {
    getMessageApi().success(i18n.t("commands:messages.imageSaved"));
  }

  return path;
};

/**
 * Copies the text recognized in an image item as plain text: the context menu's "copy text".
 * On success it shows the "text copied" toast.
 */
export const copyClipboardItemText = async (id: string) => {
  await call<void>(
    TAURI_COMMAND.COPY_CLIPBOARD_ITEM_TEXT,
    "commands:labels.copyText",
    { id },
  );

  getMessageApi().success(i18n.t("commands:messages.textCopied"));
};

/**
 * Writes back to the clipboard (no simulated paste): the context menu's "copy".
 * `plain` is an explicit plain-text action; the default copy format is decided by Rust from the
 * settings and item kind.
 * On success it shows the "copied" toast; callers need nothing else.
 */
export const writeToClipboard = async (id: string, plain: boolean) => {
  await call<void>(TAURI_COMMAND.WRITE_TO_CLIPBOARD, "commands:labels.copy", {
    id,
    plain,
  });

  getMessageApi().success(i18n.t("commands:messages.copied"));
};

/**
 * "Write back + hide the shelf + simulate the system paste" in one command.
 * `plain` is an explicit plain-text / path paste; the default paste format is decided by Rust
 * from the settings and item kind.
 * Enter, number shortcuts and the context menu all use it.
 */
export const pasteClipboardItem = (id: string, plain: boolean) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEM,
    "commands:labels.paste",
    { id, plain },
  );
};

/**
 * Pastes the QR code of a link as a PNG image, made in Rust; the history keeps only the link.
 */
export const pasteClipboardItemQr = (id: string) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEM_QR,
    "commands:labels.paste",
    { id },
  );
};

/**
 * "Paste as…": converts text items (one card, or a multi-selection in paste order) to `format`
 * (Markdown, rich text, code block, ...) in Rust and pastes the result; the history keeps the
 * originals.
 */
export const pasteClipboardItemsAs = (ids: string[], format: PasteFormat) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEMS_AS,
    "commands:labels.pasteAs",
    { format, ids },
  );
};

/**
 * Multi-select paste: pastes the items in the given order (text-only selections are joined with
 * newlines and pasted once).
 */
export const pasteClipboardItems = (ids: string[], plain: boolean) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEMS,
    "commands:labels.paste",
    { ids, plain },
  );
};

/**
 * Starts an OS-level drag-out: drags an item out of the shelf into other apps.
 *
 * - Files / Image: dragged as files, with the native OS icon as preview.
 * - Text (HTML / RTF too): the receiver picks its format; Rust draws a card from the first lines
 *   of text as preview (Windows; on macOS a PNG of the text, or the source app icon).
 *
 * macOS returns at once (the OS handles the drop async); Windows awaits until the drop.
 * Failures already got a toast in `call`; callers usually need nothing else.
 */
export const startDragClipboardItem = (id: string) => {
  return call<void>(
    TAURI_COMMAND.START_DRAG_CLIPBOARD_ITEM,
    "commands:labels.drag",
    { id },
  );
};

/**
 * Toggles favorite; `favorite` is the intended new state (for the toast text).
 * Rust returns the real state after the toggle, which callers use to update the UI.
 * On success a "favorited / unfavorited" toast; failures also say which ("favorite failed /
 * unfavorite failed").
 */
export const toggleClipboardItemFavorite = async (
  id: string,
  favorite: boolean,
  options?: QuietOption,
) => {
  const next = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_FAVORITE,
    favorite
      ? "commands:labels.toggleFavorite"
      : "commands:labels.cancelFavorite",
    { id },
  );

  if (!options?.quiet) {
    getMessageApi().success(
      i18n.t(
        next
          ? "commands:messages.favoriteAdded"
          : "commands:messages.favoriteRemoved",
      ),
    );
  }

  return next;
};

/**
 * Toggles pinned; `pinned` is the intended new state, for the failure toast text.
 * Rust returns the real state after the toggle, which callers use for the UI and list order.
 */
export const toggleClipboardItemPinned = async (
  id: string,
  pinned: boolean,
) => {
  const next = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_PINNED,
    pinned ? "commands:labels.pinItem" : "commands:labels.unpinItem",
    { id },
  );

  getMessageApi().success(
    i18n.t(
      next ? "commands:messages.itemPinned" : "commands:messages.itemUnpinned",
    ),
  );

  return next;
};

interface DeleteClipboardItemOptions {
  /** Whether the shelf shows the Favorites view ("favorites only in Favorites" rule). */
  inFavoriteView: boolean;
  isFavorite: boolean;
  isPinned: boolean;
}

/**
 * Deletes an item; the command does **not** broadcast `clipboard://updated`, so callers remove
 * it locally from the result.
 * Ordinary, favorite and pinned items each read their own confirmation switch; Rust applies the
 * protection switches and refuses a protected item (error toast, `false`).
 * On success a "deleted" toast with the undo shortcut (`messages.deletedUndo`).
 */
export const deleteClipboardItem = async (
  id: string,
  options: DeleteClipboardItemOptions,
): Promise<boolean> => {
  const { inFavoriteView, isFavorite, isPinned } = options;
  const contentSettings = settingsState.clipboard?.content;

  const needConfirm =
    (isFavorite && (contentSettings?.deleteFavoriteConfirm ?? true)) ||
    (isPinned && (contentSettings?.deletePinnedConfirm ?? true)) ||
    (!isFavorite && !isPinned && (contentSettings?.deleteConfirm ?? false));

  if (needConfirm) {
    const ok = await new Promise<boolean>((resolve) => {
      const closeDialog = registerShelfDialog();

      getModalApi().confirm({
        afterClose: closeDialog,
        cancelText: i18n.t("common:actions.cancel"),
        centered: true,
        content: i18n.t("commands:deleteConfirm.content", {
          shortcut: formatRecordedShortcut(UNDO_DELETE_KEYS),
        }),
        okButtonProps: { danger: true },
        okText: i18n.t("common:actions.delete"),
        onCancel: () => {
          resolve(false);
        },
        onOk: () => {
          resolve(true);
        },
        title: i18n.t("commands:deleteConfirm.title"),
      });
    });

    if (!ok) return false;
  }

  try {
    await call<void>(
      TAURI_COMMAND.DELETE_CLIPBOARD_ITEM,
      "commands:labels.delete",
      { id, inFavoriteView },
    );
  } catch {
    return false;
  }

  getMessageApi().success(
    i18n.t("commands:messages.deletedUndo", {
      shortcut: formatRecordedShortcut(UNDO_DELETE_KEYS),
    }),
  );

  return true;
};

/**
 * Restores the most recently deleted item (undo window kept by Rust). Rust broadcasts
 * `clipboard://updated` with `restored` so the list reloads and selects it.
 */
export const restoreDeletedClipboardItem = async () => {
  const restoredId = await call<string | null>(
    TAURI_COMMAND.RESTORE_DELETED_CLIPBOARD_ITEM,
    "commands:labels.restoreDeleted",
  );

  if (restoredId)
    getMessageApi().success(i18n.t("commands:messages.itemRestored"));

  return restoredId;
};

/**
 * Clears the history; items in a pinboard always stay, favorites and pinned items stay by
 * default and the confirmation decides whether they go too.
 */
export const clearClipboardItems = async (): Promise<boolean> => {
  const options = await confirmClearClipboardItems();

  if (!options) return false;

  const removed = await call<number>(
    TAURI_COMMAND.CLEAR_CLIPBOARD_ITEMS,
    "commands:labels.clearClipboardItems",
    {
      deleteFavorites: options.deleteFavorites,
      deletePinned: options.deletePinned,
    },
  );

  getMessageApi().success(
    i18n.t("commands:messages.clipboardItemsCleared", { count: removed }),
  );

  return true;
};

/**
 * Full plain text of a text item for the editor (the list only has the summary).
 */
export const getClipboardItemText = (id: string) => {
  return call<string>(
    TAURI_COMMAND.GET_CLIPBOARD_ITEM_TEXT,
    "commands:labels.loadText",
    { id },
  );
};

/**
 * The QR code of a link as an SVG, the same drawing `pasteClipboardItemQr` pastes. No toast: the
 * card shows the outcome.
 */
export const getLinkQrSvg = (text: string) => {
  return invoke<string>(TAURI_COMMAND.GET_LINK_QR_SVG, { text });
};

/** The "Paste as" forms that change something for one item, in menu order. */
export const listClipboardItemFormats = (id: string) => {
  return call<PasteFormatChoice[]>(
    TAURI_COMMAND.LIST_CLIPBOARD_ITEM_FORMATS,
    "commands:labels.pasteAs",
    { id },
  );
};

/**
 * What "Paste as" `format` would paste for one item, as a short plain-text excerpt for its card.
 * Read only: use count, dates and the system clipboard stay as they are. Rejects when the format
 * does not apply or the item is sensitive and masked, unless `onPurpose`: the user uncovered the card
 * to read it. No toast: the card shows the outcome.
 */
export const previewClipboardItemAs = (
  id: string,
  format: PasteFormat,
  onPurpose: boolean,
) => {
  return invoke<string>(TAURI_COMMAND.PREVIEW_CLIPBOARD_ITEM_AS, {
    format,
    id,
    onPurpose,
  });
};

/**
 * The clear text of a sensitive text card, cut like a summary: only for an explicit gesture of the
 * user, and only from the shelf window. Keep it in the card's local state while it is held, never
 * in a store or a log.
 */
export const readSensitiveClipboardItem = (id: string) => {
  return call<string>(
    TAURI_COMMAND.READ_SENSITIVE_CLIPBOARD_ITEM,
    "commands:labels.readSensitive",
    { id },
  );
};

/** Opens a copy of the selected image in the system editor. */
export const editClipboardImage = (id: string) => {
  return call<void>(
    TAURI_COMMAND.EDIT_CLIPBOARD_IMAGE,
    "commands:labels.editImage",
    { id },
  );
};

/**
 * Opens the text editor window for a text item. A refusal (missing item, masked sensitive item) is
 * shown in the calling window and no editor opens.
 */
export const openTextEditor = (id: string) => {
  return call<void>(
    TAURI_COMMAND.OPEN_TEXT_EDITOR,
    "commands:labels.loadText",
    {
      id,
    },
  );
};

/**
 * Saves edited text and returns the refreshed item. Rust also emits `clipboard://text-edited`,
 * on which the shelf patches the card and confirms the save.
 */
export const updateClipboardItemText = (id: string, text: string) => {
  return call<ClipboardItem | null>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_ITEM_TEXT,
    "commands:labels.saveText",
    { id, text },
  );
};

/**
 * Updates the note; Rust trims it and turns an empty one into `null`, returning the normalized
 * `note` and `autoFavorited`.
 * Callers copy the returned `note` into their mirror, so typing only spaces cannot leave a
 * non-empty mirror over a NULL in the DB.
 * On success a toast: "saved and favorited" when auto-favorite fired, else "saved".
 */
export const updateClipboardItemNote = async (
  id: string,
  note: string | null,
) => {
  const result = await call<UpdateNoteResult>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_ITEM_NOTE,
    "commands:labels.saveNote",
    { id, note },
  );

  getMessageApi().success(
    i18n.t(
      result.autoFavorited
        ? "commands:messages.noteSavedAndFavorited"
        : "commands:messages.noteSaved",
    ),
  );

  return result;
};

/**
 * Plays the copy sound once, for the preview button in Preferences.
 */
export const playCopySound = () => {
  return call<void>(
    TAURI_COMMAND.PLAY_COPY_SOUND,
    "commands:labels.playCopySound",
  );
};
