import { type RefObject, useEffect, useRef } from "react";
import type { VirtuosoHandle } from "react-virtuoso";
import type { Snapshot } from "valtio";
import { TAURI_EVENT } from "@/constants/events";
import {
  parseWindowOpenGroupId,
  WINDOW_OPEN_SELECTION_ALL,
  WINDOW_OPEN_SELECTION_PRESERVE,
} from "@/constants/windowOpenSelection";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardStatsState } from "@/stores/clipboardStats";
import { clipboardViewState } from "@/stores/clipboardView";
import type { ClipboardKind } from "@/types/clipboard";
import type { Window as WindowSettings } from "@/types/settings";
import { shouldRefreshCurrentGroup } from "../lib/listQuery";
import type { WindowVisibilityPayload } from "./previewController";

interface ClipboardUpdatedPayload {
  /** Items removed by a cleanup: the scheduled one, or the user's clear when `cleared` is set. */
  cleanup?: number;
  /** The user cleared the history (not the scheduled cleanup): the list goes back to the start. */
  cleared?: boolean;
  deduplicated?: boolean;
  /** Pinboards affected by a live copy. Omitted when its membership is unknown. */
  groupIds?: string[];
  id?: string;
  imported?: boolean;
  kind?: ClipboardKind;
  /** Set by Rust after an undo-delete; the list reloads and selects this id. */
  restored?: string;
}

interface UseListRefreshOptions {
  clearMultiSelection: () => void;
  closePreview: (reason: string) => void;
  /** Display setting that changes the list payload: a change reloads the visible range. */
  fileMaxCount: number;
  /** The valtio filter snapshot: a new one (any filter change) resets selection and preview. */
  filterSnapshot: Snapshot<typeof clipboardViewState>;
  isHistoryJumpPending: () => boolean;
  loadedInitial: boolean;
  placeRingAfterOpen: () => void;
  /** Display setting that changes the list payload: a change reloads the visible range. */
  redactSecrets: boolean;
  reload: () => void;
  reloadCurrentRange: () => void;
  resetModifiers: () => void;
  setSelectedId: (id: string | null) => void;
  total: number;
  virtuosoRef: RefObject<VirtuosoHandle | null>;
  windowSettings: Pick<
    WindowSettings,
    | "scrollToTopOnOpen"
    | "selectCategoryOnOpen"
    | "selectGroupOnOpen"
    | "selectRangeOnOpen"
  >;
}

/**
 * Keeps the list in step with Rust and the window: reloads on `clipboard://updated` (only at the
 * start of the list, so a scrolled position is never disturbed; later reloads wait until the user
 * is back there), never reloads while the shelf is hidden, applies the "on open" preferences when
 * the shelf shows, and resets selection and preview when the filters change.
 *
 * Returns the handler Virtuoso calls when the list reaches or leaves its start.
 */
export const useListRefresh = (options: UseListRefreshOptions) => {
  const {
    clearMultiSelection,
    closePreview,
    fileMaxCount,
    filterSnapshot,
    isHistoryJumpPending,
    loadedInitial,
    placeRingAfterOpen,
    redactSecrets,
    reload,
    reloadCurrentRange,
    resetModifiers,
    setSelectedId,
    total,
    virtuosoRef,
    windowSettings,
  } = options;
  const isAtTopRef = useRef(true);
  const deferredReloadRef = useRef(false);
  // The whole history was cleared or imported while the shelf was hidden: reload from the start
  // on show, wherever the list was.
  const historyReplacedRef = useRef(false);
  const displaySettingsMountedRef = useRef(false);
  const closePreviewRef = useRef(closePreview);
  const reloadCurrentRangeRef = useRef(reloadCurrentRange);
  // The shelf starts hidden, so the initial value is false; the first `window://visibility` show
  // event flips it. Clipboard updates arriving while hidden are deferred: a hidden window is never
  // reloaded.
  const clipboardWindowVisibleRef = useRef(false);
  closePreviewRef.current = closePreview;
  reloadCurrentRangeRef.current = reloadCurrentRange;

  // Hand the total under the same filter, returned by Rust, to the footer (shared store), so the
  // footer needs no count IPC.
  useEffect(() => {
    if (loadedInitial) clipboardStatsState.total = total;
  }, [loadedInitial, total]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: the filter snapshot is the trigger, not read inside
  useEffect(() => {
    setSelectedId(null);
    // Cards selected under the old filter may now be hidden: Enter must not paste them.
    clearMultiSelection();
    deferredReloadRef.current = false;
    closePreview("filterChange");
  }, [filterSnapshot]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: reload only on display settings that change the list payload; functions are read through refs
  useEffect(() => {
    if (!displaySettingsMountedRef.current) {
      displaySettingsMountedRef.current = true;
      return;
    }

    closePreviewRef.current("displaySettingChange");
    reloadCurrentRangeRef.current();
  }, [fileMaxCount, redactSecrets]);

  /**
   * Auto-refresh requests run only at the start of the list; elsewhere they stay pending until
   * the user is back there.
   */
  const requestReloadAtTop = () => {
    if (!isAtTopRef.current) {
      deferredReloadRef.current = true;
      return;
    }

    deferredReloadRef.current = false;
    reload();
  };

  /**
   * After a change to the whole history (cleared, imported) the old scroll position means
   * nothing: back to the start and reload, wherever the list was.
   */
  const reloadFromStart = () => {
    deferredReloadRef.current = false;
    virtuosoRef.current?.scrollToIndex({ behavior: "auto", index: 0 });
    reload();
  };

  /**
   * Consumes a pending refresh; after the scroll-to-start preference or when the user scrolls
   * back by hand.
   */
  const consumeDeferredReloadAtTop = () => {
    if (!deferredReloadRef.current) return;

    requestReloadAtTop();
  };

  /**
   * On a clipboard update: refresh only when the list is at the start; otherwise wait until the
   * user scrolls back to it, so the current position is not disturbed.
   */
  const handleClipboardUpdated = (event: {
    payload: ClipboardUpdatedPayload;
  }) => {
    const { payload } = event;
    const { category, copyOrder, groupId, range } = clipboardViewState;
    const refreshesView = shouldRefreshCurrentGroup(
      range,
      category,
      groupId,
      payload.kind,
      payload.groupIds,
    );

    // While the shelf is hidden (frozen) do not reload: only mark pending, so frequent copies
    // while hidden cause no repeated IPC + renders.
    if (!clipboardWindowVisibleRef.current) {
      if (
        !groupId ||
        payload.groupIds === void 0 ||
        payload.cleared ||
        payload.imported ||
        payload.restored ||
        payload.cleanup !== void 0 ||
        copyOrder ||
        refreshesView
      ) {
        deferredReloadRef.current = true;
      }
      if (payload.cleared || payload.imported) {
        historyReplacedRef.current = true;
      }
      return;
    }

    if (payload.cleanup !== void 0) {
      closePreview("cleanup");
      if (!clipboardViewState.copyOrder) setSelectedId(null);
      if (clipboardStatsState.total !== null) {
        clipboardStatsState.total = Math.max(
          clipboardStatsState.total - payload.cleanup,
          0,
        );
      }
      // The scheduled cleanup trims old items only: like a new copy, it waits for the start.
      if (payload.cleared) {
        reloadFromStart();
      } else if (clipboardViewState.copyOrder) {
        if (!isHistoryJumpPending()) reloadCurrentRangeRef.current();
      } else {
        requestReloadAtTop();
      }
      return;
    }

    if (payload.imported) {
      closePreview("backupImport");
      setSelectedId(null);
      reloadFromStart();
      return;
    }

    // The restored card goes back to its old place, likely in view: refetch what is shown, or
    // its selection points at a card the list has not loaded and the keys do nothing.
    if (payload.restored) {
      closePreview("restore");
      if (clipboardViewState.copyOrder && isHistoryJumpPending()) return;

      setSelectedId(payload.restored);
      reloadCurrentRangeRef.current();
      return;
    }

    if (clipboardViewState.copyOrder) {
      if (!isHistoryJumpPending()) reloadCurrentRangeRef.current();
      return;
    }

    if (!refreshesView) return;

    requestReloadAtTop();
  };

  useTauriListen<ClipboardUpdatedPayload>(
    TAURI_EVENT.CLIPBOARD_UPDATED,
    handleClipboardUpdated,
  );

  /**
   * Shelf visibility change: updates the visibility mirror; on show resets the pinboard and
   * scroll position as configured.
   */
  const handleWindowVisibility = (event: {
    payload: WindowVisibilityPayload;
  }) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    clipboardWindowVisibleRef.current = visible;
    clearMultiSelection();
    // Ctrl+digit pastes and hides the shelf while Ctrl is still down: its keyup may never arrive.
    resetModifiers();
    if (!visible) return;

    placeRingAfterOpen();
    if (historyReplacedRef.current) {
      historyReplacedRef.current = false;
      closePreview("historyReplaced");
      setSelectedId(null);
      reloadFromStart();
    } else {
      // Copies made while hidden only marked a reload; at the start of the list nothing else
      // would run it (Virtuoso reports no new "at top" change).
      consumeDeferredReloadAtTop();
    }

    const {
      scrollToTopOnOpen,
      selectCategoryOnOpen,
      selectGroupOnOpen,
      selectRangeOnOpen,
    } = windowSettings;
    const shouldResetSelection =
      selectRangeOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE ||
      selectCategoryOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE ||
      selectGroupOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE;
    if (!scrollToTopOnOpen && !shouldResetSelection) return;

    closePreview("windowOpenReset");

    if (selectRangeOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
      clipboardViewState.range = selectRangeOnOpen;
    }

    if (selectCategoryOnOpen === WINDOW_OPEN_SELECTION_ALL) {
      clipboardViewState.category = null;
    } else if (selectCategoryOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
      clipboardViewState.category = selectCategoryOnOpen;
    }

    const openGroupId = parseWindowOpenGroupId(selectGroupOnOpen);
    if (selectGroupOnOpen === WINDOW_OPEN_SELECTION_ALL) {
      clipboardViewState.groupId = null;
    } else if (openGroupId) {
      clipboardViewState.groupId = openGroupId;
    }

    if (!scrollToTopOnOpen) return;

    setSelectedId(null);
    virtuosoRef.current?.scrollToIndex({ behavior: "auto", index: 0 });
    consumeDeferredReloadAtTop();
  };

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    handleWindowVisibility,
  );

  // A link preview arrived: reload the visible cards so the link card picks it up.
  useTauriListen(TAURI_EVENT.LINK_PREVIEW_UPDATED, () => {
    if (clipboardViewState.copyOrder && isHistoryJumpPending()) return;

    reloadCurrentRangeRef.current();
  });

  const handleAtTopStateChange = (atTop: boolean) => {
    isAtTopRef.current = atTop;

    if (!atTop) return;

    consumeDeferredReloadAtTop();
  };

  return { handleAtTopStateChange };
};
