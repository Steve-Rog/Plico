import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { subscribeKey } from "valtio/utils";
import { getVersion, subscribe } from "valtio/vanilla";
import { locateClipboardHistoryItem } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import {
  clipboardSearchEdit,
  clipboardViewState,
} from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import type {
  ClipboardUpdatedPayload,
  HistoryItemLocation,
} from "@/types/clipboard";
import { getMessageApi } from "@/utils/feedback";
import { log } from "@/utils/log";

type View = typeof clipboardViewState;

/** Whether the context menu offers a jump out of the current search or collection. */
export function canShowInHistory(view: View) {
  return (
    !view.copyOrder &&
    (view.range === "favorite" ||
      view.groupId !== null ||
      view.category !== null ||
      view.dateFilter !== null ||
      view.appFilter !== null ||
      view.keyword !== "")
  );
}

/**
 * Resolves a jump without changing the source view. The request belongs to one search and one
 * opening of the shelf, and its result is accepted only while both are current.
 */
export function useHistoryNavigation() {
  const { t } = useTranslation("clipboard");
  const [historyLocation, setHistoryLocation] =
    useState<HistoryItemLocation | null>(null);
  const requestRef = useRef<{
    viewVersion: number | undefined;
    searchRevision: number;
    redactSecrets: boolean;
  } | null>(null);
  const landingRef = useRef<{ id: string; changes: number } | null>(null);
  const changesRef = useRef(0);

  const isCurrent = (request: NonNullable<typeof requestRef.current>) => {
    return (
      request === requestRef.current &&
      request.viewVersion === getVersion(clipboardViewState) &&
      request.redactSecrets ===
        settingsState.clipboard.sensitive.redactSecrets &&
      request.searchRevision === clipboardSearchEdit.revision
    );
  };

  const cancel = useCallback(() => {
    requestRef.current = null;
    landingRef.current = null;
    clipboardViewState.copyOrder = false;
    setHistoryLocation(null);
  }, []);

  useEffect(() => {
    return subscribeKey(
      clipboardViewState,
      "copyOrder",
      (active) => {
        if (!active) cancel();
      },
      true,
    );
  }, [cancel]);

  useEffect(() => {
    let redactSecrets = settingsState.clipboard.sensitive.redactSecrets;

    return subscribe(
      settingsState,
      () => {
        const current = settingsState.clipboard.sensitive.redactSecrets;
        if (current === redactSecrets) return;

        redactSecrets = current;
        cancel();
      },
      true,
    );
  }, [cancel]);

  useTauriListen<{ label: string; visible: boolean }>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    (event) => {
      if (
        event.payload.label === WINDOW_LABEL.CLIPBOARD &&
        !event.payload.visible
      ) {
        cancel();
      }
    },
  );

  useTauriListen<ClipboardUpdatedPayload>(
    TAURI_EVENT.CLIPBOARD_UPDATED,
    (event) => {
      const { cleared, imported } = event.payload;
      if (cleared || imported) {
        cancel();
      } else {
        changesRef.current += 1;
      }
    },
  );

  const showInHistory = async (id: string) => {
    if (!canShowInHistory(clipboardViewState)) return;

    const request = {
      redactSecrets: settingsState.clipboard.sensitive.redactSecrets,
      searchRevision: clipboardSearchEdit.revision,
      viewVersion: getVersion(clipboardViewState),
    };
    requestRef.current = request;

    try {
      let changes = changesRef.current;
      let location = await locateClipboardHistoryItem(id);
      if (!isCurrent(request)) return;

      // Capture and cleanup can finish during list decoration, after the read snapshot.
      if (changes !== changesRef.current) {
        changes = changesRef.current;
        location = await locateClipboardHistoryItem(id);
        if (!isCurrent(request)) return;
        if (changes !== changesRef.current) {
          getMessageApi().error(t("header.historyJumpFailed"));
          return;
        }
      }

      if (
        !location ||
        location.id !== id ||
        location.page.list[location.index - location.offset]?.id !== id
      ) {
        getMessageApi().info(t("header.historyItemUnavailable"));
        return;
      }

      landingRef.current = { changes, id };
      setHistoryLocation(location);
      clipboardViewState.range = "all";
      clipboardViewState.groupId = null;
      clipboardViewState.category = null;
      clipboardViewState.appFilter = null;
      clipboardViewState.dateFilter = null;
      clipboardViewState.keyword = "";
      clipboardViewState.copyOrder = true;
    } catch (error) {
      if (!isCurrent(request)) return;

      log.warn("history navigation failed", error);
      getMessageApi().error(t("header.historyJumpFailed"));
    } finally {
      if (requestRef.current === request) requestRef.current = null;
    }
  };

  const isHistoryJumpPending = () => {
    const request = requestRef.current;

    return (
      (clipboardViewState.copyOrder && landingRef.current !== null) ||
      (request !== null && isCurrent(request))
    );
  };

  const finishLanding = (id: string) => {
    const landing = landingRef.current;
    if (landing?.id !== id) return false;

    landingRef.current = null;

    return landing.changes !== changesRef.current;
  };

  return {
    finishLanding,
    historyLocation,
    isHistoryJumpPending,
    showInHistory,
  };
}
