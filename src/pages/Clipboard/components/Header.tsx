import { useDebounceFn, useEventListener, useUnmount } from "ahooks";
import type { MenuProps } from "antd";
import type { ChangeEvent, FC } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { subscribeKey } from "valtio/utils";
import {
  clearClipboardItems,
  setClipboardSearchTyping,
  setClipboardWindowPinned,
  showWindow,
  togglePasteStack,
} from "@/commands";
import CustomIconButton from "@/components/CustomIconButton";
import Dropdown, {
  type AppDropdownProps,
  type DropdownMenuItems,
} from "@/components/Dropdown";
import KeyHint from "@/components/KeyHint";
import Tooltip from "@/components/Tooltip";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { usePasteStackStatus } from "@/hooks/usePasteStackStatus";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { useTauriListen } from "@/hooks/useTauriListen";
import {
  clipboardSearchEdit,
  clipboardViewState,
} from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import { isShelfDialogOpen } from "@/stores/shelfDialog";
import { shelfSelectionState } from "@/stores/shelfSelection";
import { cn } from "@/utils/cn";
import { isWinClipboardWindow } from "@/utils/is";
import { SHELF_CLEAR_AFTER_HIDE_MS } from "@/utils/motion";
import { formatShortcutDisplay } from "@/utils/shortcut";
import { isTypedCharacter } from "@/utils/typeToSearch";
import { useQuietSearchRefocus } from "../hooks/useQuietSearchRefocus";
import { removeLastFilterChip } from "../lib/filterChips";
import FilterChips from "./FilterChips";
import SearchInput from "./SearchInput";

interface NavTypingPayload {
  type: "keydown" | "keyup";
  key: string;
  text?: string;
}

interface WindowVisibilityPayload {
  label: string;
  visible: boolean;
}

type HeaderMoreMenuKey = "clear" | "preference";

const MORE_ACTION_TRIGGER: AppDropdownProps["trigger"] = ["click"];
const PREFERENCE_SHORTCUT = formatShortcutDisplay("CmdOrCtrl+,", " ");

/**
 * Top bar of the shelf: logo, search box (⌘F / Ctrl+F to focus), pin window and "more" actions.
 */
const Header: FC = () => {
  const { t } = useTranslation("clipboard");
  const shelfShortcuts = useShelfShortcuts();
  const settings = useSnapshot(settingsState);
  const { multiCount } = useSnapshot(shelfSelectionState);
  const { copyOrder } = useSnapshot(clipboardViewState);
  // Bottom shelf: header children join the shared top bar (search left, groups center, actions right).
  const isShelf = settings.clipboard.window.position === "bottom";
  // macOS shelf: keys reach the WebView, and the search box stays (quietly) focused for them.
  const isMacShelf = isShelf && !isWinClipboardWindow();
  const pasteStack = usePasteStackStatus();
  const pasteStackLabel = t(
    pasteStack.active ? "header.endPasteStack" : "header.pasteStack",
  );
  const [pinned, setPinned] = useState(false);
  const [searchBlurToken, setSearchBlurToken] = useState(0);
  const [searchClearToken, setSearchClearToken] = useState(0);
  const [searchFocusToken, setSearchFocusToken] = useState(0);
  const [searchQuietFocusToken, setSearchQuietFocusToken] = useState(0);
  // Query typed through the keyboard hook while the window stays non-focusable.
  const [typedQuery, setTypedQuery] = useState("");
  const typedQueryRef = useRef("");
  const clearOnHideTimerRef = useRef<number | undefined>(void 0);
  const shelfVisibleRef = useRef(false);

  /**
   * Single handler for opening Preferences (button click / shortcut).
   */
  const handleOpenPreference = () => {
    return showWindow(WINDOW_LABEL.PREFERENCE);
  };

  /**
   * Clears the history; confirmation, toast and backend call all live in the command wrapper.
   */
  const handleClearClipboardItems = async () => {
    await clearClipboardItems();
  };

  /**
   * "More" menu dispatch: dangerous actions confirm first, Preferences opens its own window.
   */
  const handleMoreMenuClick: MenuProps["onClick"] = async (info) => {
    const key = info.key as HeaderMoreMenuKey;

    if (key === "clear") {
      await handleClearClipboardItems();

      return;
    }

    await handleOpenPreference();
  };

  /**
   * Toggles the shelf's pinned state: applied in Rust at once (read by resign_key / the
   * outside-click hook), the local state only renders the button.
   */
  const handleTogglePinned = async () => {
    const next = !pinned;

    await setClipboardWindowPinned(next);
    setPinned(next);
  };

  /**
   * Starts a Paste Stack, or ends the running one; the panel and this button follow the event.
   */
  const handleTogglePasteStack = async () => {
    try {
      await togglePasteStack();
    } catch {
      // `call` already reported the reason.
    }
  };

  /**
   * Debounced write to the shared store: while typing only the last value is kept; List reads
   * the store and queries.
   * The search box itself is not controlled by the store (uncontrolled), so IME composition is
   * never written back into it (no doubled characters).
   */
  const { cancel: cancelKeywordChange, run: handleKeywordChange } =
    useDebounceFn(
      (event: ChangeEvent<HTMLInputElement>) => {
        clipboardViewState.keyword = event.target.value.trim();
      },
      { wait: 200 },
    );

  /**
   * Bumps a token to clear the search box, and resets the query to the full list.
   */
  const clearSearch = useCallback(() => {
    cancelKeywordChange();
    clipboardViewState.keyword = "";
    typedQueryRef.current = "";
    setTypedQuery("");
    void setClipboardSearchTyping(false);

    setSearchClearToken((current) => {
      return current + 1;
    });
  }, [cancelKeywordChange]);

  useEffect(() => {
    return subscribeKey(
      clipboardViewState,
      "copyOrder",
      (active) => {
        if (!active) return;

        clearSearch();
        if (isMacShelf) {
          setSearchQuietFocusToken((current) => {
            return current + 1;
          });
        }
      },
      true,
    );
  }, [clearSearch, isMacShelf]);

  /**
   * Bumps a token to blur the search box, so reopening the window does not keep the last
   * activeElement.
   */
  const blurSearch = () => {
    setSearchBlurToken((current) => {
      return current + 1;
    });
  };

  /**
   * Bumps a token to focus the search box on the frame after the window has shown.
   */
  const focusSearch = () => {
    setSearchFocusToken((current) => {
      return current + 1;
    });
  };

  /**
   * Bumps a token to focus the search box without the focused look (macOS shelf), so typed keys
   * reach a text field and macOS composes dead keys, ⌥ characters and IME text.
   */
  const quietFocusSearch = () => {
    setSearchQuietFocusToken((current) => {
      return current + 1;
    });
  };

  const { resetPointer } = useQuietSearchRefocus({
    enabled: isMacShelf,
    onRefocus: quietFocusSearch,
    visibleRef: shelfVisibleRef,
  });

  /**
   * Applies the search preferences when the shelf shows / hides: clear the keyword for the next
   * show, focus after showing when set.
   */
  const handleWindowVisibility = (event: {
    payload: WindowVisibilityPayload;
  }) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    window.clearTimeout(clearOnHideTimerRef.current);
    shelfVisibleRef.current = visible;

    if (!visible) {
      blurSearch();

      // Cleared once the shelf has slid away, so the cards do not change during the close.
      if (settings.clipboard.search.clearOnHide) {
        clearOnHideTimerRef.current = window.setTimeout(() => {
          clearSearch();
        }, SHELF_CLEAR_AFTER_HIDE_MS);
      }

      return;
    }

    resetPointer();

    if (settings.clipboard.search.clearOnHide) {
      clearSearch();
    }

    if (!settings.clipboard.search.defaultFocus) {
      if (!isMacShelf) {
        blurSearch();

        return;
      }

      quietFocusSearch();

      return;
    }

    focusSearch();
  };

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    handleWindowVisibility,
  );

  useUnmount(() => {
    window.clearTimeout(clearOnHideTimerRef.current);
  });

  /**
   * Paste-style type-to-search on Windows: the clipboard window is not focusable, so the
   * keyboard hook forwards printable characters (and Backspace) as nav events. They edit the
   * query here without ever moving focus away from the app that will receive the paste.
   */
  const applyTypedQuery = (next: string) => {
    clipboardSearchEdit.revision += 1;
    clipboardViewState.copyOrder = false;
    typedQueryRef.current = next;
    setTypedQuery(next);
    cancelKeywordChange();
    clipboardViewState.keyword = next.trim();
    void setClipboardSearchTyping(next.length > 0);
  };

  useTauriListen<NavTypingPayload>(TAURI_EVENT.KEYBOARD_NAV, (event) => {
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
      quietFocusSearch();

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

    clipboardSearchEdit.revision += 1;
    clipboardViewState.copyOrder = false;
    typedQueryRef.current = event.target.value;
    setTypedQuery(event.target.value);
    void setClipboardSearchTyping(event.target.value.length > 0);
    handleKeywordChange(event);
  };

  const moreMenuItems: DropdownMenuItems = [
    {
      extra: PREFERENCE_SHORTCUT,
      icon: "i-lucide:settings",
      key: "preference",
      label: t("header.openPreference"),
    },
    {
      danger: true,
      icon: "i-lucide:trash-2",
      key: "clear",
      label: t("header.clearRecords"),
    },
  ];

  return (
    <div
      className={
        isShelf ? "contents" : "flex items-center justify-between p-3 pb-2"
      }
      data-tauri-drag-region
    >
      {isShelf ? null : (
        <img alt={t("header.logoAlt")} className="size-5" src="/logo.png" />
      )}

      <div className={isShelf ? "contents" : "flex items-center gap-1"}>
        <SearchInput
          allowClear
          blurToken={searchBlurToken}
          className={
            isShelf ? "shelf-glass order-1 w-80 shrink-0 rounded-full" : "w-56"
          }
          clearToken={searchClearToken}
          filters={<FilterChips />}
          focusToken={searchFocusToken}
          onBackspaceEmpty={removeLastFilterChip}
          onChange={handleSearchChange}
          placeholder={t("header.searchPlaceholder")}
          quietFocusToken={searchQuietFocusToken}
          size="small"
          typedValue={typedQuery}
          variant={isShelf ? "borderless" : "outlined"}
        />

        <div
          className={cn("order-3 flex shrink-0 items-center gap-1", {
            // Same width as the search field, so the tabs in the middle are truly centered.
            "w-80 justify-end": isShelf,
          })}
        >
          {copyOrder && (
            <span
              className="shrink-0 px-1 text-ant-secondary text-xs"
              role="status"
            >
              {t("header.copyOrder")}
            </span>
          )}
          {isShelf && (
            // Always mounted, so screen readers announce the first count too.
            <span
              className={cn(
                "mr-1 h-6 min-w-0 truncate rounded-full px-2.5 text-ant-text text-xs leading-6",
                {
                  hidden: multiCount === 0,
                  "shelf-glass shelf-pop-in": multiCount > 0,
                },
              )}
              role="status"
            >
              {multiCount > 0 &&
                t("shelf.multiSelected", { count: multiCount })}
            </span>
          )}

          <Tooltip title={pasteStackLabel}>
            <CustomIconButton
              aria-label={pasteStackLabel}
              icon={
                <span className="relative inline-flex">
                  <i aria-hidden="true" className="i-lucide:layers size-4" />
                  {pasteStack.active && pasteStack.count > 0 && (
                    <span className="absolute -top-1.5 -right-2 min-w-4 rounded-full bg-ant-light-solid px-1 text-center font-semibold text-ant-primary text-xs leading-4">
                      {pasteStack.count}
                    </span>
                  )}
                </span>
              }
              onClick={handleTogglePasteStack}
              size="small"
              type={pasteStack.active ? "primary" : "text"}
            />
          </Tooltip>

          <Tooltip title={t(pinned ? "header.unpin" : "header.pin")}>
            <CustomIconButton
              icon={
                <KeyHint
                  hintKey={shelfShortcuts.pinWindow}
                  iconName="i-lets-icons:pin"
                  onKeyPress={handleTogglePinned}
                />
              }
              onClick={handleTogglePinned}
              size="small"
              type={pinned ? "primary" : "text"}
            />
          </Tooltip>

          <Dropdown
            menu={{ items: moreMenuItems, onClick: handleMoreMenuClick }}
            tooltip={t("header.moreActions")}
            trigger={MORE_ACTION_TRIGGER}
          >
            <CustomIconButton
              icon={
                <KeyHint
                  hintKey=","
                  iconName="i-lets-icons:meatballs-menu"
                  onKeyPress={handleOpenPreference}
                />
              }
              size="small"
              type="text"
            />
          </Dropdown>
        </div>
      </div>
    </div>
  );
};

export default Header;
