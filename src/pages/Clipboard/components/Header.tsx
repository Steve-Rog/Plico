import type { MenuProps } from "antd";
import { type FC, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  clearClipboardItems,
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
import { WINDOW_LABEL } from "@/constants/windows";
import { usePasteStackStatus } from "@/hooks/usePasteStackStatus";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import { shelfSelectionState } from "@/stores/shelfSelection";
import { cn } from "@/utils/cn";
import { isWinClipboardWindow } from "@/utils/is";
import { formatShortcutDisplay } from "@/utils/shortcut";
import { useShelfSearch } from "../hooks/useShelfSearch";
import { removeLastFilterChip } from "../lib/filterChips";
import FilterChips from "./FilterChips";
import SearchInput from "./SearchInput";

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
  const { handleSearchChange, inputRef, typedQuery } = useShelfSearch(
    isMacShelf,
    settings.clipboard.search,
  );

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
          className={
            isShelf ? "shelf-glass order-1 w-80 shrink-0 rounded-full" : "w-56"
          }
          filters={<FilterChips />}
          onBackspaceEmpty={removeLastFilterChip}
          onChange={handleSearchChange}
          placeholder={t("header.searchPlaceholder")}
          ref={inputRef}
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
