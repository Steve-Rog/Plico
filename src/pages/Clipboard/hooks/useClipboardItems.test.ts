import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import { useClipboardItems } from "./useClipboardItems";

/** Hook slots of the one component under test. */
const host = vi.hoisted(() => {
  return {
    /** Effects of the last render, in call order; never run on their own. */
    effects: [] as (() => unknown)[],
    refIndex: 0,
    refs: [] as { current: unknown }[],
    state: [] as unknown[],
    stateIndex: 0,
  };
});

vi.mock("react", async (importOriginal) => {
  return {
    ...(await importOriginal<typeof import("react")>()),
    useCallback<T>(callback: T) {
      return callback;
    },
    useEffect(effect: () => unknown) {
      host.effects.push(effect);
    },
    useRef<T>(current: T) {
      const index = host.refIndex++;
      host.refs[index] ??= { current };

      return host.refs[index];
    },
    useState<T>(initial: T | (() => T)) {
      const index = host.stateIndex++;
      if (index >= host.state.length) {
        host.state[index] =
          typeof initial === "function" ? (initial as () => T)() : initial;
      }

      const setState = (next: T | ((current: T) => T)) => {
        host.state[index] =
          typeof next === "function"
            ? (next as (current: T) => T)(host.state[index] as T)
            : next;
      };

      return [host.state[index], setState];
    },
  };
});

/** Ids in the database, newest first: what Rust lists. */
let stored: string[] = [];

vi.mock("@/commands", () => {
  return {
    ensureImageThumbnail: async () => {
      return null;
    },
    listClipboardItems: async (query: ClipboardItemQuery) => {
      const offset = query.offset ?? 0;
      const limit = query.limit ?? 0;

      return {
        list: stored.slice(offset, offset + limit).map((id) => {
          return { id, kind: "text" } as ClipboardItem;
        }),
        total: stored.length,
      };
    },
  };
});

const QUERY: ClipboardItemQuery = {};

const render = (query = QUERY) => {
  host.effects = [];
  host.refIndex = 0;
  host.stateIndex = 0;

  return useClipboardItems(query);
};

const settle = async () => {
  await new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
};

/**
 * What a change of view does: the first effect of `useClipboardItems` reacts to the query and
 * empties the cache before fetching.
 */
const changeView = (query = QUERY) => {
  render(query);
  host.effects[0]?.();
};

/** Ids the cache holds, in index order. */
const cachedIds = () => {
  const items = render();
  const ids: string[] = [];
  for (let index = 0; index < items.total; index += 1) {
    const item = items.getItem(index);
    if (item) ids.push(item.id);
  }

  return ids;
};

describe("useClipboardItems", () => {
  beforeEach(() => {
    host.refs = [];
    host.state = [];
    stored = Array.from({ length: 200 }, (_value, index) => {
      return `item-${index}`;
    });
  });

  it("keeps every id once when a copy arrives while scrolled away", async () => {
    render().reload();
    await settle();
    render().loadRange(0, 29);
    await settle();
    expect(cachedIds()).toHaveLength(60);

    // A new copy goes first; the list has not refreshed yet when the next page loads.
    stored = ["new-copy", ...stored];
    render().loadRange(60, 70);
    await settle();

    const ids = cachedIds();
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("grows the view epoch once per new view, never on a reload", async () => {
    expect(render().viewEpoch).toBe(0);

    changeView();
    await settle();
    expect(render().viewEpoch).toBe(1);

    render().reload();
    await settle();
    render().reloadCurrentRange();
    await settle();
    render().loadRange(40, 60);
    await settle();
    expect(render().viewEpoch).toBe(1);

    changeView();
    await settle();
    expect(render().viewEpoch).toBe(2);
  });

  it("reports the loaded order until the new query delivers its first page", async () => {
    const mostUsed = { sort: "useCountDesc" } as const;
    const byCopy = { sort: "createdAtDesc" } as const;

    changeView(mostUsed);
    await settle();
    expect(render(byCopy).loadedOrder.sort).toBe("useCountDesc");

    changeView(byCopy);
    expect(render(byCopy).loadedInitial).toBe(false);
    expect(render(byCopy).loadedOrder.sort).toBe("useCountDesc");

    await settle();
    expect(render(byCopy).loadedInitial).toBe(true);
    expect(render(byCopy).loadedOrder.sort).toBe("createdAtDesc");
  });

  describe("lastChangeRef", () => {
    /** The last change as the list reads it. */
    const lastChange = () => {
      return render().lastChangeRef.current;
    };

    it("marks a reload of the view as a list change, with the new copy arriving", async () => {
      render().reload();
      await settle();
      expect(lastChange().kind).toBe("list");
      expect(lastChange().arrivals.size).toBe(0);

      stored = ["new-copy", ...stored];
      render().reload();
      await settle();
      expect(lastChange()).toEqual({
        arrivals: new Set(["new-copy"]),
        kind: "list",
      });
    });

    it("keeps a list change when a page that moves no card loads before it renders", async () => {
      render().reload();
      await settle();
      render().loadRange(0, 5);
      await settle();

      stored = stored.filter((id) => {
        return id !== "item-2";
      });
      render().removeItemById("item-2");
      // The removal refetches the view; the answer agrees with the cache.
      await settle();
      expect(lastChange().kind).toBe("list");

      render().loadRange(60, 70);
      await settle();
      expect(lastChange().kind).toBe("list");
    });

    it("marks a page that contradicts the cache as a page change", async () => {
      render().reload();
      await settle();
      render().loadRange(0, 29);
      await settle();

      // A copy arrived while scrolled away; the next page moves every card by one.
      stored = ["new-copy", ...stored];
      render().loadRange(60, 70);
      await settle();
      expect(lastChange().kind).toBe("page");
    });

    it("marks a removed card as a list change before the refetch", async () => {
      render().reload();
      await settle();
      render().loadRange(0, 5);
      await settle();

      stored = stored.filter((id) => {
        return id !== "item-2";
      });
      render().removeItemById("item-2");
      expect(lastChange().kind).toBe("list");
    });

    it("leaves the last change alone on a patch", async () => {
      render().reload();
      await settle();
      const before = lastChange();

      render().patchItemById("item-1", { note: "patched" });
      expect(lastChange()).toBe(before);
    });
  });
});
