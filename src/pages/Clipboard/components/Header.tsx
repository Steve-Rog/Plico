import { useDebounceFn, useEventListener } from "ahooks";
import type { MenuProps } from "antd";
import type { ChangeEvent, FC } from "react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  clearClipboardItems,
  setClipboardSearchTyping,
  setClipboardWindowPinned,
  showWindow,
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
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import { cn } from "@/utils/cn";
import { isWinClipboardWindow } from "@/utils/is";
import { formatShortcutDisplay } from "@/utils/shortcut";
import FilterChips, { removeLastFilterChip } from "./FilterChips";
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
 * 剪贴板窗口顶部条：logo、搜索框（⌘F / Ctrl+F 聚焦）、固定窗口与更多操作入口。
 */
const Header: FC = () => {
  const { t } = useTranslation("clipboard");
  const settings = useSnapshot(settingsState);
  // Bottom shelf: header children join the shared top bar (search left, groups center, actions right).
  const isShelf = settings.clipboard.window.position === "bottom";
  const [pinned, setPinned] = useState(false);
  const [searchBlurToken, setSearchBlurToken] = useState(0);
  const [searchClearToken, setSearchClearToken] = useState(0);
  const [searchFocusToken, setSearchFocusToken] = useState(0);
  // Query typed through the keyboard hook while the window stays non-focusable.
  const [typedQuery, setTypedQuery] = useState("");
  const typedQueryRef = useRef("");

  /**
   * 统一处理偏好设置入口（按钮点击/快捷键）。
   */
  const handleOpenPreference = () => {
    return showWindow(WINDOW_LABEL.PREFERENCE);
  };

  /**
   * 清空剪贴板历史；确认、toast 与后端调用统一收口在命令包装内。
   */
  const handleClearClipboardItems = async () => {
    await clearClipboardItems();
  };

  /**
   * 更多操作菜单分发：危险操作走确认弹窗，偏好设置打开独立窗口。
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
   * 切换剪贴板窗口固定态：Rust 侧立即生效（resign_key / 外部点击钩子读取），本地态仅用于按钮渲染。
   */
  const handleTogglePinned = async () => {
    const next = !pinned;

    await setClipboardWindowPinned(next);
    setPinned(next);
  };

  /**
   * 防抖写入共享 store：连续打字时仅保留最后一次值，下游 List 直接消费 store 触发查询。
   * 搜索框自身不受 store 控制（非受控），避免 IME composition 期回灌导致重复字符。
   */
  const { cancel: cancelKeywordChange, run: handleKeywordChange } =
    useDebounceFn(
      (event: ChangeEvent<HTMLInputElement>) => {
        clipboardViewState.keyword = event.target.value.trim();
      },
      { wait: 200 },
    );

  /**
   * 递增 token 触发搜索框清空，同时同步查询状态回到完整列表。
   */
  const clearSearch = () => {
    cancelKeywordChange();
    clipboardViewState.keyword = "";
    typedQueryRef.current = "";
    setTypedQuery("");
    void setClipboardSearchTyping(false);

    setSearchClearToken((current) => {
      return current + 1;
    });
  };

  /**
   * 递增 token 让搜索框失焦，避免窗口重新打开时保留上一次 activeElement。
   */
  const blurSearch = () => {
    setSearchBlurToken((current) => {
      return current + 1;
    });
  };

  /**
   * 递增 token 触发搜索框在窗口完成显示后的下一帧聚焦。
   */
  const focusSearch = () => {
    setSearchFocusToken((current) => {
      return current + 1;
    });
  };

  /**
   * 剪贴板窗口显隐变化时执行搜索框偏好：下次显示时清空关键词，显示后按设置自动聚焦。
   */
  const handleWindowVisibility = (event: {
    payload: WindowVisibilityPayload;
  }) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    if (!visible) {
      blurSearch();

      if (settings.clipboard.search.clearOnHide) {
        clearSearch();
      }

      return;
    }

    if (settings.clipboard.search.clearOnHide) {
      clearSearch();
    }

    if (!settings.clipboard.search.defaultFocus) {
      blurSearch();

      return;
    }

    focusSearch();
  };

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    handleWindowVisibility,
  );

  /**
   * Paste-style type-to-search on Windows: the clipboard window is not focusable, so the
   * keyboard hook forwards printable characters (and Backspace) as nav events. They edit the
   * query here without ever moving focus away from the app that will receive the paste.
   */
  const applyTypedQuery = (next: string) => {
    typedQueryRef.current = next;
    setTypedQuery(next);
    cancelKeywordChange();
    clipboardViewState.keyword = next.trim();
    void setClipboardSearchTyping(next.length > 0);
  };

  useTauriListen<NavTypingPayload>(TAURI_EVENT.KEYBOARD_NAV, (event) => {
    if (!isWinClipboardWindow()) return;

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
   * macOS: the shelf panel is key, so keys reach the WebView directly. Typing anywhere
   * outside an input edits the query, matching the Windows hook behavior.
   */
  const handleBrowserTyping = (event: KeyboardEvent) => {
    if (!isShelf || isWinClipboardWindow()) return;
    if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing)
      return;

    const target = event.target;
    if (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement
    )
      return;

    const typingSpace = event.key === " " && typedQueryRef.current.length > 0;
    if (event.key.length === 1 && (event.key !== " " || typingSpace)) {
      event.preventDefault();
      applyTypedQuery(typedQueryRef.current + event.key);

      return;
    }

    if (event.key !== "Backspace") return;

    if (typedQueryRef.current.length > 0) {
      event.preventDefault();
      applyTypedQuery(Array.from(typedQueryRef.current).slice(0, -1).join(""));

      return;
    }

    if (removeLastFilterChip()) event.preventDefault();
  };

  useEventListener("keydown", handleBrowserTyping);

  const handleSearchChange = (event: ChangeEvent<HTMLInputElement>) => {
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
          <Tooltip title={t(pinned ? "header.unpin" : "header.pin")}>
            <CustomIconButton
              icon={
                <KeyHint
                  hintKey="P"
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
