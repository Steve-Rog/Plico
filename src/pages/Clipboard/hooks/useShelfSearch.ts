import type { Event } from "@tauri-apps/api/event";
import { useDebounceFn, useEventListener, useUnmount } from "ahooks";
import {
  type ChangeEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { subscribeKey } from "valtio/utils";
import { setClipboardSearchTyping } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import {
  beginSearchEdit,
  clipboardViewState,
  setSearchKeyword,
} from "@/stores/clipboardView";
import { isShelfDialogOpen } from "@/stores/shelfDialog";
import type { TauriEventPayloads } from "@/types/events";
import type { Search } from "@/types/settings";
import { isWinClipboardWindow } from "@/utils/is";
import { SHELF_CLEAR_AFTER_HIDE_MS } from "@/utils/motion";
import { isTypedCharacter } from "@/utils/typeToSearch";
import type { SearchInputHandle } from "../components/SearchInput";
import { removeLastFilterChip } from "../lib/filterChips";
import { useQuietSearchRefocus } from "./useQuietSearchRefocus";

/** Coordinates the shelf query, platform-specific typing and focus on show and hide. */
export function useShelfSearch(isMacShelf: boolean, settings: Search) {
  const inputRef = useRef<SearchInputHandle>(null);
  const [typedQuery, setTypedQuery] = useState("");
  const typedQueryRef = useRef("");
  const clearOnHideTimerRef = useRef<number>(void 0);
  const shelfVisibleRef = useRef(false);

  /**
   * Debounced write to the shared store: while typing only the last value is kept; List reads
   * the store and queries.
   * The search box itself is not controlled by the store (uncontrolled), so IME composition is
   * never written back into it (no doubled characters).
   */
  const { cancel: cancelKeywordChange, run: handleKeywordChange } =
    useDebounceFn(
      (event: ChangeEvent<HTMLInputElement>) => {
        setSearchKeyword(event.target.value);
      },
      { wait: 200 },
    );

  /**
   * Clears the search box and cancels any pending keyword write.
   */
  const clearSearch = useCallback(() => {
    cancelKeywordChange();
    setSearchKeyword("");
    typedQueryRef.current = "";
    setTypedQuery("");
    void setClipboardSearchTyping(false);

    inputRef.current?.clear();
  }, [cancelKeywordChange]);

  useEffect(() => {
    return subscribeKey(
      clipboardViewState,
      "copyOrder",
      (active) => {
        if (!active) return;

        clearSearch();
        if (isMacShelf) inputRef.current?.focusQuietly();
      },
      true,
    );
  }, [clearSearch, isMacShelf]);

  const { resetPointer } = useQuietSearchRefocus({
    enabled: isMacShelf,
    onRefocus: () => {
      inputRef.current?.focusQuietly();
    },
    visibleRef: shelfVisibleRef,
  });

  /**
   * Applies the search preferences when the shelf shows / hides: clear the keyword for the next
   * show, focus after showing when set.
   */
  const handleWindowVisibility = (
    event: Event<TauriEventPayloads[typeof TAURI_EVENT.WINDOW_VISIBILITY]>,
  ) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    window.clearTimeout(clearOnHideTimerRef.current);
    shelfVisibleRef.current = visible;

    if (!visible) {
      inputRef.current?.blur();

      // Cleared once the shelf has slid away, so the cards do not change during the close.
      if (settings.clearOnHide) {
        clearOnHideTimerRef.current = window.setTimeout(() => {
          clearSearch();
        }, SHELF_CLEAR_AFTER_HIDE_MS);
      }

      return;
    }

    resetPointer();

    if (settings.clearOnHide) {
      clearSearch();
    }

    if (!settings.defaultFocus) {
      if (!isMacShelf) {
        inputRef.current?.blur();

        return;
      }

      inputRef.current?.focusQuietly();

      return;
    }

    inputRef.current?.focus();
  };

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, handleWindowVisibility);

  useUnmount(() => {
    window.clearTimeout(clearOnHideTimerRef.current);
  });

  /**
   * Paste-style type-to-search on Windows: the clipboard window is not focusable, so the
   * keyboard hook forwards printable characters (and Backspace) as nav events. They edit the
   * query here without ever moving focus away from the app that will receive the paste.
   */
  const applyTypedQuery = (next: string) => {
    beginSearchEdit();
    typedQueryRef.current = next;
    setTypedQuery(next);
    cancelKeywordChange();
    setSearchKeyword(next);
    void setClipboardSearchTyping(next.length > 0);
  };

  useTauriListen(TAURI_EVENT.KEYBOARD_NAV, (event) => {
    if (!isWinClipboardWindow() || isShelfDialogOpen()) return;

    const active = document.activeElement;
    if (
      active instanceof HTMLInputElement ||
      active instanceof HTMLTextAreaElement
    )
      return;

    const { type, key, text } = event.payload;
    if (type !== "keydown") return;

    if (text) {
      applyTypedQuery(typedQueryRef.current + text);

      return;
    }

    if (key !== "Backspace") return;

    if (typedQueryRef.current.length > 0) {
      applyTypedQuery(Array.from(typedQueryRef.current).slice(0, -1).join(""));

      return;
    }

    removeLastFilterChip();
  });

  /**
   * macOS fallback: the search box is normally focused already (quietly), so typing goes
   * straight into it. When focus is elsewhere, a printed character is added to the query by hand
   * and focus goes back to the box, so the following keys compose normally again. Only this
   * first key cannot start a dead-key or IME composition.
   */
  const handleBrowserTyping = (event: KeyboardEvent) => {
    if (!isMacShelf || event.isComposing || isShelfDialogOpen()) return;

    const target = event.target;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement
    )
      return;

    if (isTypedCharacter(event, typedQueryRef.current.length > 0)) {
      event.preventDefault();
      applyTypedQuery(typedQueryRef.current + event.key);
      inputRef.current?.focusQuietly();

      return;
    }

    if (event.metaKey || event.ctrlKey) return;

    if (event.key !== "Backspace") return;

    if (typedQueryRef.current.length > 0) {
      event.preventDefault();
      applyTypedQuery(Array.from(typedQueryRef.current).slice(0, -1).join(""));

      return;
    }

    if (removeLastFilterChip()) event.preventDefault();
  };

  useEventListener("keydown", handleBrowserTyping);

  /**
   * Text edited in the search box itself. On the macOS shelf this is type-to-search, so the
   * query applies at once, as the keys forwarded by hand did: Enter right after typing pastes
   * from the filtered list.
   */
  const handleSearchChange = (event: ChangeEvent<HTMLInputElement>) => {
    if (isMacShelf) {
      applyTypedQuery(event.target.value);

      return;
    }

    beginSearchEdit();
    typedQueryRef.current = event.target.value;
    setTypedQuery(event.target.value);
    void setClipboardSearchTyping(event.target.value.length > 0);
    handleKeywordChange(event);
  };

  return { handleSearchChange, inputRef, typedQuery };
}
