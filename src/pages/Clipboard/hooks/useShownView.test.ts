import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import { useShownView, VIEW_SKELETON_DELAY_MS } from "./useShownView";

/** Hook slots of the one component under test; effects run after a render when deps change. */
const host = vi.hoisted(() => {
  return {
    cleanups: [] as (undefined | (() => void))[],
    effectDeps: [] as (unknown[] | undefined)[],
    effectIndex: 0,
    pending: [] as { cleanupIndex: number; effect: () => unknown }[],
    refIndex: 0,
    refs: [] as { current: unknown }[],
    state: [] as unknown[],
    stateIndex: 0,
  };
});

vi.mock("react", async (importOriginal) => {
  /** Queues the effect when its deps changed; `flushEffects` runs the queue. */
  const useAnyEffect = (effect: () => unknown, deps?: unknown[]) => {
    const index = host.effectIndex++;
    const previous = host.effectDeps[index];
    const changed =
      !previous ||
      !deps ||
      deps.some((dep, depIndex) => {
        return !Object.is(dep, previous[depIndex]);
      });
    if (!changed) return;

    host.effectDeps[index] = deps;
    host.pending.push({ cleanupIndex: index, effect });
  };

  return {
    ...(await importOriginal<typeof import("react")>()),
    useEffect: useAnyEffect,
    useLayoutEffect: useAnyEffect,
    useRef<T>(current: T) {
      const index = host.refIndex++;
      host.refs[index] ??= { current };

      return host.refs[index];
    },
    useState<T>(initial: T) {
      const index = host.stateIndex++;
      if (index >= host.state.length) host.state[index] = initial;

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

/** A view's item lookup; each call is a new function, as after a new cache. */
const makeGetItem = (prefix: string) => {
  return (index: number) => {
    return { id: `${prefix}-${index}` } as ClipboardItem;
  };
};

const render = (
  getItem: (index: number) => ClipboardItem | null,
  isReady: boolean,
  total: number,
) => {
  host.effectIndex = 0;
  host.refIndex = 0;
  host.stateIndex = 0;

  const shown = useShownView({ getItem, isReady, total });

  for (const { cleanupIndex, effect } of host.pending.splice(0)) {
    host.cleanups[cleanupIndex]?.();
    const cleanup = effect();
    host.cleanups[cleanupIndex] =
      typeof cleanup === "function" ? (cleanup as () => void) : void 0;
  }

  return shown;
};

const EMPTY = () => {
  return null;
};

describe("useShownView", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    host.cleanups = [];
    host.effectDeps = [];
    host.pending = [];
    host.refs = [];
    host.state = [];
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the live cards while ready", () => {
    const history = makeGetItem("history");
    const shown = render(history, true, 10);

    expect(shown).toEqual({ getItem: history, isHeld: false, total: 10 });
  });

  it("holds the last ready cards while the next view loads", () => {
    const history = makeGetItem("history");
    render(history, true, 10);

    const shown = render(EMPTY, false, 0);

    expect(shown?.isHeld).toBe(true);
    expect(shown?.total).toBe(10);
    expect(shown?.getItem(0)?.id).toBe("history-0");
  });

  it("gives up after the delay: the skeleton", () => {
    render(makeGetItem("history"), true, 10);
    render(EMPTY, false, 0);

    vi.advanceTimersByTime(VIEW_SKELETON_DELAY_MS - 1);
    expect(render(EMPTY, false, 0)?.isHeld).toBe(true);

    vi.advanceTimersByTime(1);
    expect(render(EMPTY, false, 0)).toBeNull();
  });

  it("does not restart the delay on a second change while loading", () => {
    render(makeGetItem("history"), true, 10);
    render(EMPTY, false, 0);
    vi.advanceTimersByTime(100);

    // Another view change: a new empty cache, still not ready.
    render(
      () => {
        return null;
      },
      false,
      0,
    );
    vi.advanceTimersByTime(VIEW_SKELETON_DELAY_MS - 100);

    expect(render(EMPTY, false, 0)).toBeNull();
  });

  it("shows the new view as soon as it is ready", () => {
    render(makeGetItem("history"), true, 10);
    render(EMPTY, false, 0);

    const favorites = makeGetItem("favorites");
    const shown = render(favorites, true, 3);

    expect(shown).toEqual({ getItem: favorites, isHeld: false, total: 3 });
  });

  it("holds nothing on the first load", () => {
    expect(render(EMPTY, false, 0)).toBeNull();
  });

  it("holds nothing after an empty view", () => {
    render(EMPTY, true, 0);

    expect(render(EMPTY, false, 0)).toBeNull();
  });

  it("holds again on the next change after the new view is ready", () => {
    render(makeGetItem("history"), true, 10);
    render(EMPTY, false, 0);
    vi.advanceTimersByTime(VIEW_SKELETON_DELAY_MS);
    render(EMPTY, false, 0);

    render(makeGetItem("favorites"), true, 3);
    const shown = render(EMPTY, false, 0);

    expect(shown?.isHeld).toBe(true);
    expect(shown?.getItem(0)?.id).toBe("favorites-0");
  });
});
