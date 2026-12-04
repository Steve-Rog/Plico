import { emitTo } from "@tauri-apps/api/event";
import { useMount } from "ahooks";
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
import type { ClipboardAction } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { log } from "@/utils/log";
import { formatShortcutDisplay } from "@/utils/shortcut";
import { resolveMenuKey, resolveSubmenuKey } from "./menuKeys";

interface MenuSurfaceProps {
  children: ReactNode;
}

interface BeforeDestroyPayload {
  label: string;
}

/** A key the keyboard hook (or the root menu, for the submenu) sends to a menu window. */
interface MenuKeyPayload {
  key: string;
  shiftKey?: boolean;
}

/**
 * Renders the menu surface flush to the transparent webview bounds.
 */
const MenuSurface: FC<MenuSurfaceProps> = (props) => {
  const { children } = props;

  return (
    <div className="fixed inset-0 box-border overflow-hidden">
      <div className="box-border h-full w-full select-none rounded-2 border border-ant-border-secondary bg-ant-elevated p-1 shadow-lg">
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

  useTauriListen<ContextMenuShowPayload>(
    TAURI_EVENT.CONTEXT_MENU_SHOW,
    (event) => {
      setPayload(event.payload);
      resetHighlight(event.payload);
    },
  );

  const handleBeforeDestroy = (event: { payload: BeforeDestroyPayload }) => {
    if (event.payload.label !== WINDOW_LABEL.CONTEXT_MENU) return;

    setPayload(null);
    resetHighlight(null);
  };

  useTauriListen<BeforeDestroyPayload>(
    TAURI_EVENT.WINDOW_BEFORE_DESTROY,
    handleBeforeDestroy,
  );

  useMount(async () => {
    const latestPayload = await getContextMenuPayload();
    if (!latestPayload) return;

    setPayload(latestPayload);
    resetHighlight(latestPayload);
  });

  const handlePick = async (action: ClipboardAction) => {
    if (!payload) return;

    await emitTo(WINDOW_LABEL.CLIPBOARD, TAURI_EVENT.CLIPBOARD_MENU_ACTION, {
      action,
      itemId: payload.itemId,
    });

    await hideContextMenus();
  };

  const openSubmenu = (input: ShowContextSubmenuInput) => {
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
   * Opens the submenu of a row from the keyboard; its first pinboard starts highlighted, as in
   * Windows menus on →.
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

  useTauriListen<MenuKeyPayload>(TAURI_EVENT.KEYBOARD_MENU_NAV, handleMenuKey);

  if (!payload) return null;

  let rowIndex = 0;

  return (
    <MenuSurface>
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
 * Renders the secondary Windows custom context menu window.
 */
export const ContextSubmenu: FC = () => {
  const [payload, setPayload] = useState<ShowContextSubmenuInput | null>(null);
  /** Highlighted pinboard (hover or the keys the root menu forwards), -1 for none. */
  const [activeIndex, setActiveIndex] = useState(-1);
  /** The same pinboard for forwarded keys, which can arrive faster than React renders. */
  const activeIndexRef = useRef(-1);
  const payloadRef = useRef<ShowContextSubmenuInput | null>(null);

  const highlight = (index: number) => {
    activeIndexRef.current = index;
    setActiveIndex(index);
  };

  /**
   * Shows a payload; one opened from the keyboard starts on its first pinboard.
   */
  const applyPayload = (next: ShowContextSubmenuInput | null) => {
    payloadRef.current = next;
    setPayload(next);
    highlight(next?.highlightFirst ? 0 : -1);
  };

  useTauriListen<ShowContextSubmenuInput>(
    TAURI_EVENT.CONTEXT_SUBMENU_SHOW,
    (event) => {
      applyPayload(event.payload);
    },
  );

  const handleBeforeDestroy = (event: { payload: BeforeDestroyPayload }) => {
    if (event.payload.label !== WINDOW_LABEL.CONTEXT_SUBMENU) return;

    applyPayload(null);
  };

  useTauriListen<BeforeDestroyPayload>(
    TAURI_EVENT.WINDOW_BEFORE_DESTROY,
    handleBeforeDestroy,
  );

  useMount(async () => {
    const latestPayload = await getContextSubmenuPayload();
    if (!latestPayload) return;

    applyPayload(latestPayload);
  });

  /**
   * Sends the picked row to the shelf and closes the menus: a "paste as" format sends its own
   * action, a pinboard is the parent action's `groupId`.
   */
  const pickGroup = async (groupId: string) => {
    if (!payload) return;

    const group = payload.groups.find((candidate) => {
      return candidate.id === groupId;
    });
    const message = group?.action
      ? { action: group.action, itemId: payload.itemId }
      : { action: payload.action, groupId, itemId: payload.itemId };

    await emitTo(
      WINDOW_LABEL.CLIPBOARD,
      TAURI_EVENT.CLIPBOARD_MENU_ACTION,
      message,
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
    );
    if (!action) return;

    if (action.id === "highlight") {
      highlight(action.index);
      return;
    }

    const group = current.groups[action.index];
    if (group) void pickGroup(group.id);
  };

  useTauriListen<MenuKeyPayload>(
    TAURI_EVENT.CONTEXT_SUBMENU_KEY,
    handleSubmenuKey,
  );

  if (!payload) return null;

  return (
    <MenuSurface>
      {payload.groups.map((group, index) => {
        return (
          <button
            className={cn(
              "flex h-8 w-full cursor-pointer items-center gap-2 rounded-1.5 border-0 bg-transparent px-3 text-left text-sm transition-colors",
              { "bg-ant-text-hover": activeIndex === index },
            )}
            data-group-id={group.id}
            data-index={index}
            key={group.id}
            onClick={handleGroupClick}
            onPointerEnter={handleGroupPointerEnter}
            onPointerLeave={handleGroupPointerLeave}
            type="button"
          >
            <span
              className={cn("size-4 text-ant-primary", {
                "i-lucide:check": group.checked,
              })}
            />
            <span className="truncate">{group.label}</span>
          </button>
        );
      })}
    </MenuSurface>
  );
};

export default ContextMenu;
