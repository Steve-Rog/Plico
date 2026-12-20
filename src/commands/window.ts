/**
 * Windows: show / hide, lifecycle, the shelf state, preview and context menus.
 */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import type { ClipboardAction } from "@/types/clipboard";
import { log } from "@/utils/log";
import { call, toAppError } from "./core";
import type {
  ClipboardPreviewPayload,
  ClipboardPreviewState,
  ContextMenuShowPayload,
  PreviewAnchorRect,
  ShowContextSubmenuInput,
  TextEditorSession,
  WindowLifecycleSnapshot,
} from "./types";

/**
 * Opens Preferences on a given setting. Works also after Preferences was released for being idle
 * (it is rebuilt, then scrolls),
 * instead of the frontend's `showWindow` + `emitTo` (the rebuild is async and loses the event).
 */
export const openPreferenceWithHighlight = (settingId: string) => {
  return call<void>(
    TAURI_COMMAND.OPEN_PREFERENCE_WITH_HIGHLIGHT,
    "commands:labels.openWindow",
    { settingId },
  );
};

/**
 * Takes the highlight target Rust kept while Preferences was being rebuilt, to scroll after the
 * rebuild.
 * No toast on failure: an internal catch-up signal, only logged.
 */
export const takePendingPreferenceHighlight = async () => {
  try {
    return await invoke<string | null>(
      TAURI_COMMAND.TAKE_PENDING_PREFERENCE_HIGHLIGHT,
    );
  } catch (error) {
    log.error("take pending preference highlight failed", toAppError(error));

    return null;
  }
};

/**
 * Shows a window by label (Preferences, the shelf, ...).
 */
export const showWindow = (label: string) => {
  return call<void>(TAURI_COMMAND.SHOW_WINDOW, "commands:labels.openWindow", {
    label,
  });
};

/**
 * Hides a window by label (Preferences, the shelf, ...).
 */
export const hideWindow = (label: string) => {
  return call<void>(TAURI_COMMAND.HIDE_WINDOW, "commands:labels.closeWindow", {
    label,
  });
};

/**
 * Reports that this WebView finished its basic setup; Rust's lifecycle manager moves the window
 * to ready.
 * No toast on failure: the ready handshake is an internal signal, only logged.
 */
export const notifyWindowReady = async (label: string) => {
  try {
    await invoke<void>(TAURI_COMMAND.NOTIFY_WINDOW_READY, { label });
  } catch (error) {
    log.error("notify window ready failed", toAppError(error));
  }
};

export const getPendingShelfOpen = () => {
  return invoke<number | null>(TAURI_COMMAND.GET_PENDING_SHELF_OPEN);
};

export const notifyShelfViewReady = (openingId: number) => {
  return invoke<boolean>(TAURI_COMMAND.NOTIFY_SHELF_VIEW_READY, { openingId });
};

/**
 * Marks whether the window has an unsaved draft; while any owner is set Rust delays the idle
 * destroy.
 */
export const setWindowDirty = async (
  label: string,
  owner: string,
  dirty: boolean,
) => {
  try {
    await invoke<void>(TAURI_COMMAND.SET_WINDOW_DIRTY, {
      dirty,
      label,
      owner,
    });
  } catch (error) {
    log.error("set window dirty failed", toAppError(error));
  }
};

/**
 * Takes a short keep-alive lease on the window, so a native dialog or long task is not cut by the
 * idle destroy.
 */
export const acquireWindowKeepalive = async (
  label: string,
  owner: string,
  reason: string,
  timeoutMs?: number,
) => {
  try {
    await invoke<void>(TAURI_COMMAND.ACQUIRE_WINDOW_KEEPALIVE, {
      label,
      owner,
      reason,
      timeoutMs,
    });
  } catch (error) {
    log.error("acquire window keepalive failed", toAppError(error));
  }
};

/**
 * Releases a keep-alive lease.
 */
export const releaseWindowKeepalive = async (label: string, owner: string) => {
  try {
    await invoke<void>(TAURI_COMMAND.RELEASE_WINDOW_KEEPALIVE, {
      label,
      owner,
    });
  } catch (error) {
    log.error("release window keepalive failed", toAppError(error));
  }
};

/**
 * Reads the window lifecycle debug snapshot.
 */
export const getWindowLifecycleSnapshot = async () => {
  try {
    return await invoke<WindowLifecycleSnapshot[]>(
      TAURI_COMMAND.GET_WINDOW_LIFECYCLE_SNAPSHOT,
    );
  } catch (error) {
    log.error("get window lifecycle snapshot failed", toAppError(error));

    return [];
  }
};

/**
 * Shows or hides the macOS Dock / Windows taskbar icon.
 */
export const showTaskbarIcon = (visible: boolean) => {
  return call<void>(
    TAURI_COMMAND.SHOW_TASKBAR_ICON,
    "commands:labels.setTaskbarIcon",
    {
      visible,
    },
  );
};

/**
 * One soft trackpad tick (macOS; Rust does nothing elsewhere). No toast on failure: a missed tick
 * is only logged.
 */
export const hapticTick = async () => {
  try {
    await invoke<void>(TAURI_COMMAND.HAPTIC_TICK);
  } catch (error) {
    log.warn("haptic tick failed", toAppError(error));
  }
};

/**
 * Sets the shelf's pinned state: applies in Rust at once (resign_key / outside-click auto-hide).
 */
export const setClipboardWindowPinned = (pinned: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_WINDOW_PINNED,
    "commands:labels.setClipboardWindowPinned",
    {
      pinned,
    },
  );
};

/**
 * Pauses the shelf's auto-hide for a while, so it stays visible during native dialogs such as a
 * file picker.
 */
export const setClipboardWindowAutoHideSuspended = (suspended: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_WINDOW_AUTO_HIDE_SUSPENDED,
    "commands:labels.setClipboardWindowAutoHideSuspended",
    {
      suspended,
    },
  );
};

/**
 * Windows shelf edit mode: focusable while an input is active, not focusable again when editing
 * ends.
 */
export const setClipboardWindowEditing = async (editing: boolean) => {
  try {
    await invoke<void>(TAURI_COMMAND.SET_CLIPBOARD_WINDOW_EDITING, {
      editing,
    });
  } catch (error) {
    log.error("set clipboard window editing failed", toAppError(error));
  }
};

/**
 * Opens or moves the system-level clipboard preview overlay.
 * `anchor` is the list item's rectangle in the shelf webview's client coordinates.
 */
export const showClipboardPreview = (
  itemId: string,
  anchor: PreviewAnchorRect,
) => {
  return call<ClipboardPreviewState | null>(
    TAURI_COMMAND.SHOW_CLIPBOARD_PREVIEW,
    "commands:labels.openPreview",
    { anchor, itemId },
  );
};

/**
 * Closes the system-level clipboard preview overlay.
 */
export const closeClipboardPreview = () => {
  return call<void>(
    TAURI_COMMAND.CLOSE_CLIPBOARD_PREVIEW,
    "commands:labels.closePreview",
  );
};

/**
 * Closes the text editor window and gives the keyboard back to the shelf.
 */
export const closeTextEditor = () => {
  return call<void>(
    TAURI_COMMAND.CLOSE_TEXT_EDITOR,
    "commands:labels.closeTextEditor",
  );
};

/**
 * The current editor session, for the editor window's first render; null when none is open.
 */
export const getTextEditorSession = async () => {
  try {
    return await invoke<TextEditorSession | null>(
      TAURI_COMMAND.GET_TEXT_EDITOR_SESSION,
    );
  } catch (error) {
    log.error("get text editor session failed", toAppError(error));

    return null;
  }
};

/**
 * The latest state, for the preview window's first render.
 */
export const getClipboardPreviewState = () => {
  return call<ClipboardPreviewState | null>(
    TAURI_COMMAND.GET_CLIPBOARD_PREVIEW_STATE,
    "commands:labels.loadPreviewState",
  );
};

/**
 * Reads the normalized payload the preview window's Content Viewer needs.
 */
export const getClipboardPreviewPayload = (itemId: string) => {
  return call<ClipboardPreviewPayload | null>(
    TAURI_COMMAND.GET_CLIPBOARD_PREVIEW_PAYLOAD,
    "commands:labels.loadPreviewContent",
    { itemId },
  );
};

/** Where and what the item menu shows besides the item's own actions. */
export interface ItemMenuOptions {
  /** A point of the shelf's viewport (CSS px) for a menu opened from the keyboard. */
  anchor?: { x: number; y: number };
  /** The multi-selection the item belongs to, in paste order (2+ ids). */
  pasteAsIds?: string[];
  /** Only the "paste as" formats, as a menu of their own (⌥ / Alt+Enter). */
  pasteAsOnly?: boolean;
}

/** The multi-selection the last item menu was opened for. */
let menuPasteAsTarget: { ids: string[]; itemId: string } = {
  ids: [],
  itemId: "",
};

/**
 * The items a "paste as" pick from the menu of `itemId` converts: the multi-selection the menu
 * was opened for, or the item alone.
 */
export const getMenuPasteAsIds = (itemId: string) => {
  const { ids, itemId: target } = menuPasteAsTarget;

  return target === itemId && ids.length > 1 ? ids : [itemId];
};

/**
 * Shows the item context menu at the cursor in the shelf (Rust owns the menu instance), or at
 * `anchor` (a point of the shelf's viewport, CSS px) when it is opened from the keyboard. With
 * `pasteAsOnly` the menu holds only the "paste as" formats (⌥ / Alt+Enter). `pasteAsIds` is the
 * multi-selection the item belongs to (paste order): its "paste as" formats fit all of them, and
 * a pick converts that same list ([`getMenuPasteAsIds`]), even if the selection changed meanwhile.
 *
 * After a click Rust emits `clipboard://menu-action` with `{action, itemId}`,
 * which `List.tsx` listens to once and dispatches to the existing handlers (toast / confirm
 * modal / local mirror sync).
 *
 * The menu lifecycle lives in Rust to avoid tauri-apps/tauri#9470: a frontend `Menu.new` that is
 * garbage-collected right after `popup` makes clicks crash / hang through muda on Windows.
 */
export const popupClipboardItemMenu = (
  itemId: string,
  availableActions: ClipboardAction[],
  currentGroupIds: string[],
  isFavorite: boolean,
  isPinned: boolean,
  hasNote: boolean,
  options: ItemMenuOptions = {},
) => {
  const { anchor, pasteAsIds = [], pasteAsOnly = false } = options;

  menuPasteAsTarget = { ids: pasteAsIds, itemId };

  return call<void>(
    TAURI_COMMAND.POPUP_CLIPBOARD_ITEM_MENU,
    "commands:labels.openMenu",
    {
      input: {
        anchor,
        availableActions,
        currentGroupIds,
        hasNote,
        isFavorite,
        isPinned,
        itemId,
        pasteAsIds,
        pasteAsOnly,
      },
    },
  );
};

/**
 * Reads the payload to render in the Windows custom context menu window.
 * Used for the first render after the window was destroyed and rebuilt; failures are only logged.
 */
export const getContextMenuPayload = async () => {
  try {
    return await invoke<ContextMenuShowPayload | null>(
      TAURI_COMMAND.GET_CONTEXT_MENU_PAYLOAD,
    );
  } catch (error) {
    log.error("get context menu payload failed", toAppError(error));

    return null;
  }
};

/**
 * Reads the payload to render in the Windows custom submenu window.
 * Used for the first render after the window was destroyed and rebuilt; failures are only logged.
 */
export const getContextSubmenuPayload = async () => {
  try {
    return await invoke<ShowContextSubmenuInput | null>(
      TAURI_COMMAND.GET_CONTEXT_SUBMENU_PAYLOAD,
    );
  } catch (error) {
    log.error("get context submenu payload failed", toAppError(error));

    return null;
  }
};

/**
 * Shows the Windows custom submenu window.
 * Internal menu lifecycle commands only log failures, so hovering never bothers the user.
 */
export const showContextSubmenu = async (input: ShowContextSubmenuInput) => {
  try {
    await invoke<void>(TAURI_COMMAND.SHOW_CONTEXT_SUBMENU, { input });
  } catch (error) {
    log.error("show context submenu failed", toAppError(error));
  }
};

/**
 * Hides the Windows custom submenu window.
 */
export const hideContextSubmenu = async () => {
  try {
    await invoke<void>(TAURI_COMMAND.HIDE_CONTEXT_SUBMENU);
  } catch (error) {
    log.error("hide context submenu failed", toAppError(error));
  }
};

/**
 * Hides the Windows custom main menu and submenu windows.
 */
export const hideContextMenus = async () => {
  try {
    await invoke<void>(TAURI_COMMAND.HIDE_CONTEXT_MENUS);
  } catch (error) {
    log.error("hide context menus failed", toAppError(error));
  }
};

/**
 * Type-to-search (Windows shelf): tells the keyboard hook whether the search query is
 * non-empty, so Space types a space instead of opening the preview.
 */
export const setClipboardSearchTyping = (active: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_SEARCH_TYPING,
    "commands:labels.setClipboardSearchTyping",
    {
      active,
    },
  );
};
