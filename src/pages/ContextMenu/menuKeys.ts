/**
 * Keyboard of the Windows item context menu, as pure functions. The menu windows never take
 * focus, so the Rust keyboard hook sends them `keyboard://menu-nav` while the menu is open; the
 * root menu resolves each key here and forwards the keys of an open submenu to that window.
 */

export interface MenuKeyContext {
  /** Highlighted row, -1 when none is (the menu opened under the mouse). */
  activeIndex: number;
  count: number;
  /** Whether the row opens a submenu ("Move to pinboard"). */
  hasSubmenu: (index: number) => boolean;
  /** A submenu opened from the keyboard owns ↑ / ↓ / Enter until ← or Esc closes it. */
  submenuOpen: boolean;
}

export type MenuKeyAction =
  | { id: "close" }
  | { id: "closeSubmenu" }
  | { id: "forwardToSubmenu" }
  | { id: "highlight"; index: number }
  | { id: "openSubmenu"; index: number }
  | { id: "pick"; index: number };

/** Sent by the hook when a Ctrl shortcut acts on the card: the menu closes, as after a pick. */
export const MENU_DISMISS_KEY = "Dismiss";

/**
 * The root menu's action for a key, or null when the key does nothing there.
 */
export function resolveMenuKey(
  key: string,
  shiftKey: boolean,
  context: MenuKeyContext,
): MenuKeyAction | null {
  const { activeIndex, count, hasSubmenu, submenuOpen } = context;

  if (key === MENU_DISMISS_KEY) return { id: "close" };

  if (key === "Escape") {
    return submenuOpen ? { id: "closeSubmenu" } : { id: "close" };
  }

  if (submenuOpen) {
    return key === "ArrowLeft"
      ? { id: "closeSubmenu" }
      : { id: "forwardToSubmenu" };
  }

  const step = getMenuStep(key, shiftKey);
  if (step !== 0) {
    return { id: "highlight", index: moveMenuIndex(activeIndex, count, step) };
  }

  if (activeIndex < 0 || activeIndex >= count) return null;

  if (key === "ArrowRight") {
    return hasSubmenu(activeIndex)
      ? { id: "openSubmenu", index: activeIndex }
      : null;
  }

  if (key !== "Enter" && key !== " ") return null;

  return hasSubmenu(activeIndex)
    ? { id: "openSubmenu", index: activeIndex }
    : { id: "pick", index: activeIndex };
}

/**
 * The submenu's action for a key forwarded by the root menu: it only moves and picks.
 */
export function resolveSubmenuKey(
  key: string,
  shiftKey: boolean,
  activeIndex: number,
  count: number,
): Extract<MenuKeyAction, { id: "highlight" | "pick" }> | null {
  const step = getMenuStep(key, shiftKey);
  if (step !== 0) {
    return { id: "highlight", index: moveMenuIndex(activeIndex, count, step) };
  }

  if (key !== "Enter" && key !== " ") return null;
  if (activeIndex < 0 || activeIndex >= count) return null;

  return { id: "pick", index: activeIndex };
}

/**
 * The next highlighted row, wrapping at both ends; from no highlight ↓ starts at the first row
 * and ↑ at the last, as in Windows menus.
 */
export function moveMenuIndex(
  activeIndex: number,
  count: number,
  step: -1 | 1,
) {
  if (count <= 0) return -1;
  if (activeIndex < 0 || activeIndex >= count)
    return step === 1 ? 0 : count - 1;

  return (activeIndex + step + count) % count;
}

/**
 * ↓ / Tab move down, ↑ / Shift+Tab move up; 0 for any other key.
 */
function getMenuStep(key: string, shiftKey: boolean): -1 | 0 | 1 {
  if (key === "ArrowDown") return 1;
  if (key === "ArrowUp") return -1;
  if (key !== "Tab") return 0;

  return shiftKey ? -1 : 1;
}
