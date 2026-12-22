import type { MenuProps } from "antd";
import type { FC } from "react";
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
import { shelfOverviewState } from "@/stores/shelfOverview";
import { shelfSelectionState } from "@/stores/shelfSelection";
import { shelfWindowState } from "@/stores/shelfWindow";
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
 * Top bar of the shelf, on both sides of the tabs (`Group`): search box (⌘F / Ctrl+F to focus),
 * Paste Stack, pin window and "more" actions.
 */
const Header: FC = () => {
  const { t } = useTranslation("clipboard");
  const shelfShortcuts = useShelfShortcuts();
  const settings = useSnapshot(settingsState);
  const { multiCount } = useSnapshot(shelfSelectionState);
  const { copyOrder } = useSnapshot(clipboardViewState);
  // macOS shelf: keys reach the WebView, and the search box stays (quietly) focused for them.
  const isMacShelf = !isWinClipboardWindow();
  const pasteStack = usePasteStackStatus();
  const pasteStackLabel = t(
    pasteStack.active ? "header.endPasteStack" : "header.pasteStack",
  );
  const { pinned } = useSnapshot(shelfWindowState);
  const { isOpen: isOverviewOpen } = useSnapshot(shelfOverviewState);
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
   * outside-click hook); the store mirror renders the button and tells the list.
   */
  const handleTogglePinned = async () => {
    const next = !pinned;

    await setClipboardWindowPinned(next);
    shelfWindowState.pinned = next;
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

  const handleToggleOverview = () => {
    shelfOverviewState.isOpen = !isOverviewOpen;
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
    // No wrapper: the parts join the shared top bar (search left, tabs center, actions right).
    <>
      <SearchInput
        allowClear
        className="shelf-glass order-1 w-80 shrink-0 rounded-full"
        filters={<FilterChips />}
        onBackspaceEmpty={removeLastFilterChip}
        onChange={handleSearchChange}
        placeholder={t("header.searchPlaceholder")}
        ref={inputRef}
        size="small"
        typedValue={typedQuery}
        variant="borderless"
      />

      {/* Same width as the search field, so the tabs in the middle are truly centered. */}
      <div className="order-3 flex w-80 shrink-0 items-center justify-end gap-1">
        {copyOrder && (
          <span
            className="shrink-0 px-1 text-ant-secondary text-xs"
            role="status"
          >
            {t("header.copyOrder")}
          </span>
        )}
        {/* Always mounted, so screen readers announce the first count too. */}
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
          {multiCount > 0 && t("shelf.multiSelected", { count: multiCount })}
        </span>

        <Tooltip title={t("header.overview")}>
          <CustomIconButton
            aria-label={t("header.overview")}
            aria-pressed={isOverviewOpen}
            icon={<i aria-hidden="true" className="i-lucide:grid-3x3 size-4" />}
            onClick={handleToggleOverview}
            size="small"
            type={isOverviewOpen ? "primary" : "text"}
          />
        </Tooltip>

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
    </>
  );
};

export default Header;
