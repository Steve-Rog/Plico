import { type RefObject, useEffect, useRef } from "react";
import type { VirtuosoHandle } from "react-virtuoso";
import type { Snapshot } from "valtio";
import { getPendingShelfOpen } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_OPEN_SELECTION_PRESERVE } from "@/constants/windowOpenSelection";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import {
  applyWindowOpenSelection,
  clipboardViewState,
} from "@/stores/clipboardView";
import type { ClipboardUpdatedPayload } from "@/types/clipboard";
import type { TauriEventPayload } from "@/types/events";
import type { Window as WindowSettings } from "@/types/settings";
import { log } from "@/utils/log";
import { shouldRefreshCurrentGroup } from "../lib/listQuery";

interface UseListRefreshOptions {
  clearMultiSelection: () => void;
  closePreview: (reason: string) => void;
  /** Display setting that changes the list payload: a change reloads the visible range. */
  fileMaxCount: number;
  /** The valtio filter snapshot: a new one (any filter change) resets selection and preview. */
  filterSnapshot: Snapshot<typeof clipboardViewState>;
  /** Keeps the active card active when a card received from the network goes before it. */
  holdActive: (index?: number) => void;
  isHistoryJumpPending: () => boolean;
  /** Display setting that changes the list payload: a change reloads the visible range. */
  redactSecrets: boolean;
  /** Ends `holdActive`. */
  releaseActive: () => void;
  reload: () => void;
  reloadCurrentRange: () => void;
  resetModifiers: () => void;
  setSelectedId: (id: string | null) => void;
  setOpeningId: (id: number | undefined) => void;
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
    holdActive,
    isHistoryJumpPending,
    redactSecrets,
    releaseActive,
    reload,
    reloadCurrentRange,
    resetModifiers,
    setSelectedId,
    setOpeningId,
    virtuosoRef,
    windowSettings,
  } = options;
  const isAtTopRef = useRef(true);
  const deferredReloadRef = useRef(false);
  const deferredPreviewRef = useRef(false);
  const openingSlideRef = useRef(false);
  // The last card that arrived while the shelf was open came from the network.
  const receivedRef = useRef(false);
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
  const visibilityVersionRef = useRef(0);
  closePreviewRef.current = closePreview;
  reloadCurrentRangeRef.current = reloadCurrentRange;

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
   * the user is back there. A received card must not become the active one by itself; a local copy
   * does as always.
   */
  const requestReloadAtTop = () => {
    if (!isAtTopRef.current) {
      deferredReloadRef.current = true;
      return;
    }

    deferredReloadRef.current = false;
    // At the start of the list the first visible card is the first one.
    if (receivedRef.current) {
      holdActive(0);
    } else {
      releaseActive();
    }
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
   * Resumes automatic updates after a hidden or moving shelf, using one reload if a new page
   * also covers any link preview that arrived in the meantime.
   */
  const refreshAfterPause = () => {
    const previewPending = deferredPreviewRef.current;
    deferredPreviewRef.current = false;
    if (historyReplacedRef.current) {
      historyReplacedRef.current = false;
      closePreview("historyReplaced");
      setSelectedId(null);
      reloadFromStart();
      return;
    }

    const reloadsAtTop = deferredReloadRef.current && isAtTopRef.current;
    consumeDeferredReloadAtTop();
    if (
      !reloadsAtTop &&
      previewPending &&
      !(clipboardViewState.copyOrder && isHistoryJumpPending())
    ) {
      reloadCurrentRangeRef.current();
    }
  };

  /**
   * Keeps new copies and previews from changing the painted opening view during the native slide.
   */
  const holdOpeningUpdates = () => {
    openingSlideRef.current = true;

    return () => {
      if (!openingSlideRef.current) return;

      openingSlideRef.current = false;
      if (clipboardWindowVisibleRef.current) refreshAfterPause();
    };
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

    // Hidden and entering shelves accumulate changes for the next stationary view.
    if (!clipboardWindowVisibleRef.current || openingSlideRef.current) {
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
      if (isHistoryJumpPending()) return;

      if (payload.received) {
        holdActive();
      } else {
        releaseActive();
      }
      reloadCurrentRangeRef.current();
      return;
    }

    if (!refreshesView) return;

    receivedRef.current = payload.received === true;

    requestReloadAtTop();
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_UPDATED, handleClipboardUpdated);

  /**
   * Shelf visibility change: updates the visibility mirror; on show resets the pinboard and
   * scroll position as configured.
   */
  const handleWindowVisibility = (event: {
    payload: TauriEventPayload<typeof TAURI_EVENT.WINDOW_VISIBILITY>;
  }) => {
    const { label, openingId, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    visibilityVersionRef.current += 1;
    setOpeningId(visible ? openingId : void 0);
    clipboardWindowVisibleRef.current = visible;
    openingSlideRef.current = false;
    // What arrived while hidden is in front of the user from the start: nothing to protect.
    receivedRef.current = false;
    releaseActive();
    clearMultiSelection();
    // Ctrl+digit pastes and hides the shelf while Ctrl is still down: its keyup may never arrive.
    resetModifiers();
    if (!visible) return;

    refreshAfterPause();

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

    applyWindowOpenSelection(windowSettings);

    if (!scrollToTopOnOpen) return;

    setSelectedId(null);
    virtuosoRef.current?.scrollToIndex({ behavior: "auto", index: 0 });
    consumeDeferredReloadAtTop();
  };

  /**
   * A cold webview may mount after Rust sent the show event. A later visibility event takes
   * precedence over this read, so an old opening cannot reset the filters after a hide.
   */
  const recoverOpening = async (subscribed: boolean) => {
    if (!subscribed || visibilityVersionRef.current > 0) return;

    try {
      const openingId = await getPendingShelfOpen();
      if (typeof openingId !== "number" || visibilityVersionRef.current > 0)
        return;

      handleWindowVisibility({
        payload: { label: WINDOW_LABEL.CLIPBOARD, openingId, visible: true },
      });
    } catch (error) {
      log.warn("recover shelf opening failed", error);
    }
  };

  useTauriListen(
    TAURI_EVENT.WINDOW_VISIBILITY,
    handleWindowVisibility,
    recoverOpening,
  );

  // A link preview arrived: reload the visible cards so the link card picks it up.
  useTauriListen(TAURI_EVENT.LINK_PREVIEW_UPDATED, () => {
    if (!clipboardWindowVisibleRef.current || openingSlideRef.current) {
      deferredPreviewRef.current = true;
      return;
    }
    if (clipboardViewState.copyOrder && isHistoryJumpPending()) return;

    reloadCurrentRangeRef.current();
  });

  const handleAtTopStateChange = (atTop: boolean) => {
    isAtTopRef.current = atTop;

    if (!atTop || openingSlideRef.current) return;

    consumeDeferredReloadAtTop();
  };

  return { handleAtTopStateChange, holdOpeningUpdates };
};
