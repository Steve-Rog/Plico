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

  const edge = getMenuEdge(key, count);
  if (edge !== null) return { id: "highlight", index: edge };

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
 * The submenu's action for a key forwarded by the root menu: it only moves and picks, skipping
 * the disabled rows.
 */
export function resolveSubmenuKey(
  key: string,
  shiftKey: boolean,
  activeIndex: number,
  count: number,
  isDisabled: (index: number) => boolean = () => {
    return false;
  },
): Extract<MenuKeyAction, { id: "highlight" | "pick" }> | null {
  const step = getMenuStep(key, shiftKey);
  if (step !== 0) {
    const next = moveMenuIndex(activeIndex, count, step);

    return {
      id: "highlight",
      index: findEnabledIndex(next, count, step, isDisabled),
    };
  }

  const edge = getMenuEdge(key, count);
  if (edge !== null) {
    const inward = key === "End" ? -1 : 1;

    return {
      id: "highlight",
      index: findEnabledIndex(edge, count, inward, isDisabled),
    };
  }

  if (key !== "Enter" && key !== " ") return null;
  if (activeIndex < 0 || activeIndex >= count) return null;
  if (isDisabled(activeIndex)) return null;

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
 * The first row that can be picked from `start` on, wrapping; -1 when every row is disabled.
 */
export function findEnabledIndex(
  start: number,
  count: number,
  step: -1 | 1,
  isDisabled: (index: number) => boolean,
) {
  let index = start;

  for (let tries = 0; tries < count; tries += 1) {
    if (!isDisabled(index)) return index;

    index = moveMenuIndex(index, count, step);
  }

  return -1;
}

/**
 * Home / End highlight the first / last row; null for any other key or an empty menu.
 */
function getMenuEdge(key: string, count: number) {
  if (count <= 0) return null;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;

  return null;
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
