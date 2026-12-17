import { emitTo } from "@tauri-apps/api/event";
import {
  type FC,
  Fragment,
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
  type Ref,
  useRef,
  useState,
} from "react";
import {
  type ContextMenuShowPayload,
  type ContextSubmenuGroupInput,
  getContextMenuPayload,
  getContextSubmenuPayload,
  hideContextMenus,
  hideContextSubmenu,
  type ShowContextSubmenuInput,
  showContextSubmenu,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { useTauriSnapshot } from "@/hooks/useTauriSnapshot";
import type { ClipboardAction } from "@/types/clipboard";
import type { TauriEventPayload } from "@/types/events";
import type { DeviceId } from "@/types/lan";
import { cn } from "@/utils/cn";
import { log } from "@/utils/log";
import { formatShortcutDisplay } from "@/utils/shortcut";
import {
  findEnabledIndex,
  resolveMenuKey,
  resolveSubmenuKey,
} from "./menuKeys";

type MenuKeyPayload = TauriEventPayload<typeof TAURI_EVENT.KEYBOARD_MENU_NAV>;

interface MenuSurfaceProps {
  children: ReactNode;
  /** The submenu moves in from the left, the root menu from above. */
  isSubmenu?: boolean;
  /** Changes on every show, so the entrance plays again in the reused window. */
  showCount: number;
}

/**
 * Renders the menu surface flush to the transparent webview bounds.
 */
const MenuSurface: FC<MenuSurfaceProps> = (props) => {
  const { children, isSubmenu = false, showCount } = props;

  return (
    <div className="fixed inset-0 box-border overflow-hidden">
      <div
        className={cn(
          "box-border h-full w-full select-none rounded-2 border border-ant-border-secondary bg-ant-elevated p-1 shadow-lg",
          {
            "context-menu-in": !isSubmenu,
            "context-submenu-in": isSubmenu,
          },
        )}
        key={showCount}
      >
        {children}
      </div>
    </div>
  );
};

/**
 * Renders the root Windows custom context menu window. It never takes focus: its keys come from
 * the Rust keyboard hook (`keyboard://menu-nav`) while it is open.
 */
const ContextMenu: FC = () => {
  const [payload, setPayload] = useState<ContextMenuShowPayload | null>(null);
  const [showCount, setShowCount] = useState(0);
  const [activeSubmenuAction, setActiveSubmenuAction] =
    useState<ClipboardAction | null>(null);
  /** Highlighted row (hover or arrows), -1 for none. */
  const [activeIndex, setActiveIndex] = useState(-1);
  /** The same row for the hook keys, which can arrive faster than React renders. */
  const activeIndexRef = useRef(-1);
  /** The open submenu was opened from the keyboard, so it gets ↑ / ↓ / Enter. */
  const [submenuKeyboard, setSubmenuKeyboard] = useState(false);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const items = payload?.groups.flat() ?? [];

  const highlight = (index: number) => {
    activeIndexRef.current = index;
    setActiveIndex(index);
  };

  /**
   * A new menu starts on the row Rust picked: none under the mouse, the first from Shift+F10 /
   * the Menu key, the last "paste as" format from Alt+Enter.
   */
  const resetHighlight = (next: ContextMenuShowPayload | null) => {
    setActiveSubmenuAction(null);
    highlight(next?.highlightIndex ?? -1);
    setSubmenuKeyboard(false);
  };

  useTauriSnapshot(
    TAURI_EVENT.CONTEXT_MENU_SHOW,
    getContextMenuPayload,
    (next) => {
      if (!next) return;

      setPayload(next);
      setShowCount(countShow);
      resetHighlight(next);
    },
  );

  const handleBeforeDestroy = (event: {
    payload: TauriEventPayload<typeof TAURI_EVENT.WINDOW_BEFORE_DESTROY>;
  }) => {
    if (event.payload.label !== WINDOW_LABEL.CONTEXT_MENU) return;

    setPayload(null);
    resetHighlight(null);
  };

  useTauriListen(TAURI_EVENT.WINDOW_BEFORE_DESTROY, handleBeforeDestroy);

  const handlePick = async (action: ClipboardAction) => {
    if (!payload) return;

    await emitTo(WINDOW_LABEL.CLIPBOARD, TAURI_EVENT.CLIPBOARD_MENU_ACTION, {
      action,
      itemId: payload.itemId,
    });

    await hideContextMenus();
  };

  const openSubmenu = (input: ShowContextSubmenuInput) => {
    // The pointer came back to the row whose submenu is open: showing it again would replay its
    // entrance. A submenu the keys opened is shown again, to hand it to the mouse.
    if (activeSubmenuAction === input.action && !submenuKeyboard) return;

    setActiveSubmenuAction(input.action);
    setSubmenuKeyboard(false);
    void showContextSubmenu(input);
  };

  const closeSubmenu = () => {
    setActiveSubmenuAction(null);
    setSubmenuKeyboard(false);
    void hideContextSubmenu();
  };

  /**
   * Opens the submenu of a row from the keyboard; its first row that can be picked starts
   * highlighted, as in Windows menus on →.
   */
  const openSubmenuFromKeyboard = async (index: number) => {
    const item = items[index];
    const button = itemRefs.current[index];
    if (!payload || !item?.groups?.length || !button) return;

    const rect = button.getBoundingClientRect();

    setActiveSubmenuAction(item.action);
    setSubmenuKeyboard(true);
    await showContextSubmenu({
      action: item.action,
      anchor: {
        height: rect.height,
        left: rect.left,
        top: rect.top,
        width: rect.width,
      },
      groups: item.groups,
      highlightFirst: true,
      itemId: payload.itemId,
    });
  };

  const forwardToSubmenu = async (key: MenuKeyPayload) => {
    try {
      await emitTo(
        WINDOW_LABEL.CONTEXT_SUBMENU,
        TAURI_EVENT.CONTEXT_SUBMENU_KEY,
        key,
      );
    } catch (error) {
      log.warn("forward key to context submenu failed", error);
    }
  };

  /**
   * A key from the hook: move the highlight, pick, open / close the submenu or close the menu.
   */
  const handleMenuKey = (event: { payload: MenuKeyPayload }) => {
    if (!payload) return;

    const { key, shiftKey = false } = event.payload;
    const action = resolveMenuKey(key, shiftKey, {
      activeIndex: activeIndexRef.current,
      count: items.length,
      hasSubmenu: (index) => {
        return (items[index]?.groups?.length ?? 0) > 0;
      },
      submenuOpen: submenuKeyboard && activeSubmenuAction !== null,
    });
    if (!action) return;

    switch (action.id) {
      case "close":
        void hideContextMenus();
        return;
      case "closeSubmenu":
        closeSubmenu();
        return;
      case "forwardToSubmenu":
        void forwardToSubmenu(event.payload);
        return;
      case "highlight":
        if (activeSubmenuAction !== null) closeSubmenu();

        highlight(action.index);
        return;
      case "openSubmenu":
        void openSubmenuFromKeyboard(action.index);
        return;
      case "pick": {
        const item = items[action.index];
        if (item) void handlePick(item.action);

        return;
      }
    }
  };

  useTauriListen(TAURI_EVENT.KEYBOARD_MENU_NAV, handleMenuKey);

  if (!payload) return null;

  let rowIndex = 0;

  return (
    <MenuSurface showCount={showCount}>
      {payload.groups.map((group, groupIndex) => {
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: backend-defined group order is stable.
          <Fragment key={groupIndex}>
            {groupIndex > 0 && <div className="my-1 h-px bg-ant-split" />}
            {group.map((item) => {
              const index = rowIndex;
              rowIndex += 1;

              const setItemRef = (element: HTMLButtonElement | null) => {
                itemRefs.current[index] = element;
              };

              return (
                <ContextMenuItem
                  accelerator={item.accelerator}
                  action={item.action}
                  groups={item.groups ?? []}
                  index={index}
                  isActive={activeSubmenuAction === item.action}
                  isDanger={item.action === "delete"}
                  isHighlighted={activeIndex === index}
                  itemId={payload.itemId}
                  key={item.action}
                  label={item.label}
                  onCloseSubmenu={closeSubmenu}
                  onHighlight={highlight}
                  onOpenSubmenu={openSubmenu}
                  onPick={handlePick}
                  ref={setItemRef}
                />
              );
            })}
          </Fragment>
        );
      })}
    </MenuSurface>
  );
};

interface ContextMenuItemProps {
  accelerator: string | null;
  action: ClipboardAction;
  groups: ContextSubmenuGroupInput[];
  /** Row position in the whole menu, for the keyboard highlight. */
  index: number;
  /** Its submenu is open. */
  isActive: boolean;
  isDanger: boolean;
  /** Highlighted by the mouse or the arrows. */
  isHighlighted: boolean;
  itemId: string;
  label: string;
  onCloseSubmenu: () => void;
  onHighlight: (index: number) => void;
  onOpenSubmenu: (input: ShowContextSubmenuInput) => void;
  onPick: (action: ClipboardAction) => void;
  ref: Ref<HTMLButtonElement>;
}

/**
 * Renders a root menu item and asks Rust to show the submenu window when needed.
 */
const ContextMenuItem: FC<ContextMenuItemProps> = (props) => {
  const {
    accelerator,
    action,
    groups,
    index,
    isActive,
    isDanger,
    isHighlighted,
    itemId,
    label,
    onCloseSubmenu,
    onHighlight,
    onOpenSubmenu,
    onPick,
    ref,
  } = props;
  const hasGroups = groups.length > 0;

  const handleClick = () => {
    if (hasGroups) return;

    onPick(action);
  };

  /**
   * Leaving a row clears the highlight, unless its submenu is open (the pointer is on its way
   * there).
   */
  const handlePointerLeave = () => {
    if (isActive) return;

    onHighlight(-1);
  };

  const handlePointerEnter = (event: PointerEvent<HTMLButtonElement>) => {
    onHighlight(index);

    if (!hasGroups) {
      onCloseSubmenu();

      return;
    }

    const rect = event.currentTarget.getBoundingClientRect();
    onOpenSubmenu({
      action,
      anchor: {
        height: rect.height,
        left: rect.left,
        top: rect.top,
        width: rect.width,
      },
      groups,
      itemId,
    });
  };

  return (
    <button
      className={cn(
        "flex h-8 w-full cursor-pointer items-center justify-between rounded-1.5 border-0 bg-transparent px-3 text-sm transition-colors",
        {
          "bg-ant-error text-ant-light-solid": isDanger && isHighlighted,
          "bg-ant-text-hover": (isActive || isHighlighted) && !isDanger,
          "text-ant-error": isDanger && !isHighlighted,
        },
      )}
      onClick={handleClick}
      onPointerEnter={handlePointerEnter}
      onPointerLeave={handlePointerLeave}
      ref={ref}
      type="button"
    >
      <span className="truncate">{label}</span>
      {hasGroups ? (
        <span className="i-lucide:chevron-right ml-3 size-4 text-ant-description" />
      ) : (
        accelerator && (
          <span className="ml-3 whitespace-nowrap text-ant-description text-xs">
            {formatShortcutDisplay(accelerator)}
          </span>
        )
      )}
    </button>
  );
};

/**
 * Next value of a menu's show counter.
 */
const countShow = (current: number) => {
  return current + 1;
};

/**
 * The message a picked submenu row sends to the shelf: its own action ("paste as" format, "add
 * device"), the device to send to, or the pinboard as the parent action's `groupId`.
 */
const toMenuAction = (
  payload: ShowContextSubmenuInput,
  row: ContextSubmenuGroupInput,
): TauriEventPayload<typeof TAURI_EVENT.CLIPBOARD_MENU_ACTION> => {
  const { action, itemId } = payload;

  if (row.action) return { action: row.action, itemId };

  if (action === "sendTo") {
    const device = { id: row.id as DeviceId, name: row.label };

    return { action, device, itemId };
  }

  return { action, groupId: row.id, itemId };
};

/**
 * Renders the secondary Windows custom context menu window.
 */
export const ContextSubmenu: FC = () => {
  const [payload, setPayload] = useState<ShowContextSubmenuInput | null>(null);
  const [showCount, setShowCount] = useState(0);
  /** Highlighted row (hover or the keys the root menu forwards), -1 for none. */
  const [activeIndex, setActiveIndex] = useState(-1);
  /** The same row for forwarded keys, which can arrive faster than React renders. */
  const activeIndexRef = useRef(-1);
  const payloadRef = useRef<ShowContextSubmenuInput | null>(null);

  const highlight = (index: number) => {
    activeIndexRef.current = index;
    setActiveIndex(index);
  };

  /**
   * Shows a payload; one opened from the keyboard starts on its first row that can be picked.
   */
  const applyPayload = (next: ShowContextSubmenuInput | null) => {
    payloadRef.current = next;
    setPayload(next);
    highlight(
      next?.highlightFirst
        ? findEnabledIndex(0, next.groups.length, 1, (index) => {
            return next.groups[index].disabled;
          })
        : -1,
    );
  };

  useTauriSnapshot(
    TAURI_EVENT.CONTEXT_SUBMENU_SHOW,
    getContextSubmenuPayload,
    (next) => {
      if (!next) return;

      applyPayload(next);
      setShowCount(countShow);
    },
  );

  const handleBeforeDestroy = (event: {
    payload: TauriEventPayload<typeof TAURI_EVENT.WINDOW_BEFORE_DESTROY>;
  }) => {
    if (event.payload.label !== WINDOW_LABEL.CONTEXT_SUBMENU) return;

    applyPayload(null);
  };

  useTauriListen(TAURI_EVENT.WINDOW_BEFORE_DESTROY, handleBeforeDestroy);

  /**
   * Sends the picked row to the shelf and closes the menus.
   */
  const pickGroup = async (groupId: string) => {
    if (!payload) return;

    const group = payload.groups.find((candidate) => {
      return candidate.id === groupId;
    });
    if (!group || group.disabled) return;

    await emitTo(
      WINDOW_LABEL.CLIPBOARD,
      TAURI_EVENT.CLIPBOARD_MENU_ACTION,
      toMenuAction(payload, group),
    );

    await hideContextMenus();
  };

  const handleGroupClick = (event: MouseEvent<HTMLButtonElement>) => {
    const groupId = event.currentTarget.dataset.groupId;
    if (!groupId) return;

    void pickGroup(groupId);
  };

  const handleGroupPointerEnter = (event: PointerEvent<HTMLButtonElement>) => {
    highlight(Number(event.currentTarget.dataset.index));
  };

  const handleGroupPointerLeave = () => {
    highlight(-1);
  };

  /**
   * A key the root menu forwarded while this submenu holds the keyboard.
   */
  const handleSubmenuKey = (event: { payload: MenuKeyPayload }) => {
    const current = payloadRef.current;
    if (!current) return;

    const { key, shiftKey = false } = event.payload;
    const action = resolveSubmenuKey(
      key,
      shiftKey,
      activeIndexRef.current,
      current.groups.length,
      (index) => {
        return current.groups[index].disabled;
      },
    );
    if (!action) return;

    if (action.id === "highlight") {
      highlight(action.index);
      return;
    }

    const group = current.groups[action.index];
    if (group) void pickGroup(group.id);
  };

  useTauriListen(TAURI_EVENT.CONTEXT_SUBMENU_KEY, handleSubmenuKey);

  if (!payload) return null;

  return (
    <MenuSurface isSubmenu showCount={showCount}>
      {payload.groups.map((group, index) => {
        return (
          <Fragment key={group.id}>
            {group.separatorBefore && (
              <div className="my-1 h-px bg-ant-split" />
            )}
            {group.hint ? (
              <div className="flex h-12 items-center gap-2 px-3 text-ant-secondary text-xs">
                <span className="i-lucide:lock size-4 shrink-0" />
                <span className="line-clamp-2">{group.label}</span>
              </div>
            ) : (
              <button
                className={cn(
                  "flex h-8 w-full items-center gap-2 rounded-1.5 border-0 bg-transparent px-3 text-left text-sm transition-colors",
                  {
                    "bg-ant-text-hover": activeIndex === index,
                    "cursor-default text-ant-text-disabled": group.disabled,
                    "cursor-pointer": !group.disabled,
                  },
                )}
                data-group-id={group.id}
                data-index={index}
                disabled={group.disabled}
                onClick={handleGroupClick}
                onPointerEnter={
                  group.disabled ? void 0 : handleGroupPointerEnter
                }
                onPointerLeave={
                  group.disabled ? void 0 : handleGroupPointerLeave
                }
                type="button"
              >
                {payload.action !== "sendTo" && (
                  <span
                    className={cn("size-4 text-ant-primary", {
                      "i-lucide:check": group.checked,
                    })}
                  />
                )}
                <span className="truncate">{group.label}</span>
                {group.detail && (
                  <span className="shrink-0 text-ant-description">
                    {group.detail}
                  </span>
                )}
              </button>
            )}
          </Fragment>
        );
      })}
    </MenuSurface>
  );
};

export default ContextMenu;
