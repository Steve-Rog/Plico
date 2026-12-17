import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import { useShelfSelection } from "./useShelfSelection";

/** Hook slots of the one component under test. */
const host = vi.hoisted(() => {
  return {
    refIndex: 0,
    refs: [] as { current: unknown }[],
    state: [] as unknown[],
    stateIndex: 0,
  };
});

vi.mock("react", async (importOriginal) => {
  return {
    ...(await importOriginal<typeof import("react")>()),
    useEffect() {},
    useMemo<T>(factory: () => T) {
      return factory();
    },
    useRef<T>(current: T) {
      const index = host.refIndex++;
      host.refs[index] ??= { current };

      return host.refs[index];
    },
    useState<T>(initial: T) {
      const index = host.stateIndex++;
      if (index >= host.state.length) host.state[index] = initial;

      const setState = (next: T) => {
        host.state[index] = next;
      };

      return [host.state[index], setState];
    },
  };
});

vi.mock("ahooks", () => {
  return { useUnmount() {} };
});

/** Loaded cards by index; a missing index is a card still loading. */
let loaded = new Map<number, string>();
let total = 0;

const render = () => {
  host.refIndex = 0;
  host.stateIndex = 0;

  return useShelfSelection({
    findItemById: (id) => {
      return [...loaded.values()].includes(id)
        ? ({ id } as ClipboardItem)
        : null;
    },
    getItem: (index) => {
      const id = loaded.get(index);

      return id ? ({ id } as ClipboardItem) : null;
    },
    getItemIndexById: (id) => {
      for (const [index, value] of loaded) {
        if (value === id) return index;
      }

      return null;
    },
    total,
  });
};

describe("useShelfSelection activeIndex", () => {
  beforeEach(() => {
    host.refs = [];
    host.state = [];
    loaded = new Map([
      [0, "a"],
      [1, "b"],
      [2, "c"],
    ]);
    total = 10;
  });

  it("has no active card in an empty list", () => {
    loaded = new Map();
    total = 0;

    expect(render().activeIndex).toBeNull();
  });

  it("is the first visible card without a selection", () => {
    expect(render().activeIndex).toBe(0);

    render().setFirstVisibleIndex(2);
    expect(render().activeIndex).toBe(2);
  });

  it("is the selected card", () => {
    render().setSelectedId("b");

    expect(render().activeIndex).toBe(1);
  });

  it("is null while the card is still loading", () => {
    render().setSelectedId("gone");
    expect(render().activeIndex).toBeNull();

    render().setSelectedId(null);
    render().setFirstVisibleIndex(5);
    expect(render().activeIndex).toBeNull();
  });
});
