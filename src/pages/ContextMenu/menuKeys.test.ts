import { describe, expect, it } from "vitest";
import {
  MENU_DISMISS_KEY,
  type MenuKeyContext,
  moveMenuIndex,
  resolveMenuKey,
  resolveSubmenuKey,
} from "./menuKeys";

/**
 * A menu of four rows where row 2 opens the pinboard submenu.
 */
const context = (fields: Partial<MenuKeyContext> = {}): MenuKeyContext => {
  return {
    activeIndex: -1,
    count: 4,
    hasSubmenu: (index) => {
      return index === 2;
    },
    submenuOpen: false,
    ...fields,
  };
};

describe("moveMenuIndex", () => {
  it("starts at the first row going down and the last going up", () => {
    expect(moveMenuIndex(-1, 4, 1)).toBe(0);
    expect(moveMenuIndex(-1, 4, -1)).toBe(3);
  });

  it("wraps at both ends", () => {
    expect(moveMenuIndex(3, 4, 1)).toBe(0);
    expect(moveMenuIndex(0, 4, -1)).toBe(3);
  });

  it("has no row in an empty menu", () => {
    expect(moveMenuIndex(-1, 0, 1)).toBe(-1);
  });
});

describe("resolveMenuKey", () => {
  it("moves with arrows and Tab / Shift+Tab", () => {
    expect(resolveMenuKey("ArrowDown", false, context())).toEqual({
      id: "highlight",
      index: 0,
    });
    expect(
      resolveMenuKey("ArrowUp", false, context({ activeIndex: 1 })),
    ).toEqual({ id: "highlight", index: 0 });
    expect(resolveMenuKey("Tab", true, context({ activeIndex: 0 }))).toEqual({
      id: "highlight",
      index: 3,
    });
  });

  it("goes to the first / last row with Home / End", () => {
    expect(resolveMenuKey("Home", false, context({ activeIndex: 2 }))).toEqual({
      id: "highlight",
      index: 0,
    });
    expect(resolveMenuKey("End", false, context())).toEqual({
      id: "highlight",
      index: 3,
    });
    expect(resolveSubmenuKey("End", false, 0, 3)).toEqual({
      id: "highlight",
      index: 2,
    });
  });

  it("picks the highlighted row with Enter or Space", () => {
    expect(resolveMenuKey("Enter", false, context({ activeIndex: 1 }))).toEqual(
      { id: "pick", index: 1 },
    );
    expect(resolveMenuKey(" ", false, context({ activeIndex: 0 }))).toEqual({
      id: "pick",
      index: 0,
    });
  });

  it("does nothing on Enter before a row is highlighted", () => {
    expect(resolveMenuKey("Enter", false, context())).toBeNull();
  });

  it("opens the submenu with → or Enter on its row only", () => {
    expect(
      resolveMenuKey("ArrowRight", false, context({ activeIndex: 2 })),
    ).toEqual({ id: "openSubmenu", index: 2 });
    expect(resolveMenuKey("Enter", false, context({ activeIndex: 2 }))).toEqual(
      { id: "openSubmenu", index: 2 },
    );
    expect(
      resolveMenuKey("ArrowRight", false, context({ activeIndex: 1 })),
    ).toBeNull();
  });

  it("hands an open submenu every key but ← and Esc, which close it", () => {
    const open = context({ activeIndex: 2, submenuOpen: true });

    expect(resolveMenuKey("ArrowDown", false, open)).toEqual({
      id: "forwardToSubmenu",
    });
    expect(resolveMenuKey("Enter", false, open)).toEqual({
      id: "forwardToSubmenu",
    });
    expect(resolveMenuKey("ArrowLeft", false, open)).toEqual({
      id: "closeSubmenu",
    });
    expect(resolveMenuKey("Escape", false, open)).toEqual({
      id: "closeSubmenu",
    });
  });

  it("closes the menu on Esc or a Ctrl shortcut", () => {
    expect(resolveMenuKey("Escape", false, context())).toEqual({
      id: "close",
    });
    expect(
      resolveMenuKey(MENU_DISMISS_KEY, false, context({ submenuOpen: true })),
    ).toEqual({ id: "close" });
  });
});

describe("resolveSubmenuKey", () => {
  it("moves and picks", () => {
    expect(resolveSubmenuKey("ArrowDown", false, -1, 3)).toEqual({
      id: "highlight",
      index: 0,
    });
    expect(resolveSubmenuKey("Enter", false, 1, 3)).toEqual({
      id: "pick",
      index: 1,
    });
  });

  it("ignores Enter with no highlighted pinboard", () => {
    expect(resolveSubmenuKey("Enter", false, -1, 3)).toBeNull();
  });
});
