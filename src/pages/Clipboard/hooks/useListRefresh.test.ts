import { beforeEach, describe, expect, it, vi } from "vitest";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_OPEN_SELECTION_PRESERVE } from "@/constants/windowOpenSelection";
import { WINDOW_LABEL } from "@/constants/windows";
import {
  clipboardViewState,
  enterCopyOrder,
  exitCopyOrder,
} from "@/stores/clipboardView";
import type { ClipboardItem, ClipboardUpdatedPayload } from "@/types/clipboard";
import { useListRefresh } from "./useListRefresh";
import { useShelfSelection } from "./useShelfSelection";

type Listener = (event: { payload: unknown }) => void;

/** Hook slots and event listeners of the one component under test. */
const host = vi.hoisted(() => {
  return {
    getPendingShelfOpen: vi.fn<() => Promise<number | null>>(),
    listeners: new Map<string, Listener>(),
    onListen: new Map<string, (subscribed: boolean) => unknown>(),
    refIndex: 0,
    refs: [] as { current: unknown }[],
    setOpeningId: vi.fn(),
    state: [] as unknown[],
    stateIndex: 0,
  };
});

vi.mock("@/commands", () => {
  return { getPendingShelfOpen: host.getPendingShelfOpen };
});

vi.mock("@/utils/log", () => {
  return { log: { warn: vi.fn() } };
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

      const setState = (next: T | ((previous: T) => T)) => {
        host.state[index] =
          typeof next === "function"
            ? (next as (previous: T) => T)(host.state[index] as T)
            : next;
      };

      return [host.state[index], setState];
    },
  };
});

vi.mock("ahooks", () => {
  return { useUnmount() {} };
});

vi.mock("@/hooks/useTauriListen", () => {
  return {
    useTauriListen(
      event: string,
      listener: Listener,
      onReady?: (subscribed: boolean) => unknown,
    ) {
      host.listeners.set(event, listener);
      if (onReady) host.onListen.set(event, onReady);
    },
  };
});

/** Cards in the database, and the ones the list loaded. */
let stored: string[] = [];
let loaded: string[] = [];

const findItemById = (id: string) => {
  return loaded.includes(id) ? ({ id } as ClipboardItem) : null;
};

const getItem = (index: number) => {
  const id = loaded[index];

  return id ? ({ id } as ClipboardItem) : null;
};

const load = () => {
  loaded = [...stored];
};

const render = () => {
  host.refIndex = 0;
  host.stateIndex = 0;
  const selection = useShelfSelection({
    findItemById,
    getItem,
    getItemIndexById: (id) => {
      const index = loaded.indexOf(id);

      return index < 0 ? null : index;
    },
    total: loaded.length,
  });
  const refresh = useListRefresh({
    clearMultiSelection: selection.clearMultiSelection,
    closePreview() {},
    fileMaxCount: 3,
    filterSnapshot: clipboardViewState,
    holdActive: selection.holdActive,
    isHistoryJumpPending: () => {
      return false;
    },
    redactSecrets: true,
    releaseActive: selection.releaseActive,
    reload: load,
    reloadCurrentRange: load,
    resetModifiers() {},
    setOpeningId: host.setOpeningId,
    setSelectedId: selection.setSelectedId,
    virtuosoRef: { current: null },
    windowSettings: {
      scrollToTopOnOpen: false,
      selectCategoryOnOpen: WINDOW_OPEN_SELECTION_PRESERVE,
      selectGroupOnOpen: WINDOW_OPEN_SELECTION_PRESERVE,
      selectRangeOnOpen: WINDOW_OPEN_SELECTION_PRESERVE,
    },
  });

  return { ...refresh, selection };
};

const emit = (event: string, payload: unknown) => {
  render();
  host.listeners.get(event)?.({ payload });
};

/** A card goes first in the history: copied here, or received from another device. */
const arrive = (id: string, payload: ClipboardUpdatedPayload) => {
  stored = [
    id,
    ...stored.filter((value) => {
      return value !== id;
    }),
  ];
  emit(TAURI_EVENT.CLIPBOARD_UPDATED, { id, kind: "text", ...payload });
};

const receive = (id: string) => {
  arrive(id, { received: true });
};

const copy = (id: string) => {
  arrive(id, {});
};

const show = (visible: boolean) => {
  emit(TAURI_EVENT.WINDOW_VISIBILITY, {
    label: WINDOW_LABEL.CLIPBOARD,
    visible,
  });
};

/** The card Enter would paste. */
const activeId = () => {
  return render().selection.getActiveItem()?.id;
};

beforeEach(() => {
  host.listeners.clear();
  host.onListen.clear();
  host.getPendingShelfOpen.mockReset();
  host.setOpeningId.mockClear();
  host.refs = [];
  host.state = [];
  stored = ["a", "b", "c"];
  exitCopyOrder();
  load();
  show(true);
});

describe("shelf opening view", () => {
  it("applies a hidden copy when asked for the opening view", () => {
    show(false);
    copy("new");
    expect(loaded).toEqual(["a", "b", "c"]);

    emit(TAURI_EVENT.WINDOW_VISIBILITY, {
      label: WINDOW_LABEL.CLIPBOARD,
      openingId: 7,
      visible: true,
    });

    expect(host.setOpeningId).toHaveBeenLastCalledWith(7);
    expect(loaded).toEqual(["new", "a", "b", "c"]);
  });

  it("holds an automatic refresh until the ready view has finished sliding", () => {
    const release = render().holdOpeningUpdates();
    copy("during slide");
    emit(TAURI_EVENT.LINK_PREVIEW_UPDATED, { urlHash: "fixture" });
    expect(loaded).toEqual(["a", "b", "c"]);

    release();

    expect(loaded).toEqual(["during slide", "a", "b", "c"]);
  });

  it("recovers an opening requested before the listener was installed", async () => {
    host.refs = [];
    render();
    host.getPendingShelfOpen.mockResolvedValue(11);

    await host.onListen.get(TAURI_EVENT.WINDOW_VISIBILITY)?.(true);

    expect(host.setOpeningId).toHaveBeenLastCalledWith(11);
  });
});

describe("active card while the shelf is open", () => {
  it("stays when a card is received", () => {
    receive("remote");
    expect(loaded).toEqual(["remote", "a", "b", "c"]);
    expect(activeId()).toBe("a");

    receive("remote 2");
    expect(activeId()).toBe("a");
  });

  it("stays when a received text only moves up a card already there", () => {
    receive("c");
    expect(loaded).toEqual(["c", "a", "b"]);
    expect(activeId()).toBe("a");
  });

  it("stays on the user's choice", () => {
    render().selection.setSelectedId("b");
    receive("remote");
    copy("local");
    expect(activeId()).toBe("b");
  });

  it("becomes the new card for a local copy, also after a received one", () => {
    copy("local");
    expect(activeId()).toBe("local");

    receive("remote");
    expect(activeId()).toBe("local");
    copy("local 2");
    expect(activeId()).toBe("local 2");
  });

  it("stays when the received card shows only back at the start", () => {
    render().handleAtTopStateChange(false);
    receive("remote");
    expect(loaded).toEqual(["a", "b", "c"]);

    render().handleAtTopStateChange(true);
    expect(loaded[0]).toBe("remote");
    expect(activeId()).toBe("a");
  });

  it.each(["list start first", "visible range first"])(
    "is the first card after a jump back to the start, %s",
    (order) => {
      render().selection.setFirstVisibleIndex(2);
      render().handleAtTopStateChange(false);
      receive("remote");

      // Virtuoso reports both before the next render.
      const { handleAtTopStateChange, selection } = render();
      if (order === "list start first") {
        handleAtTopStateChange(true);
        selection.setFirstVisibleIndex(0);
      } else {
        selection.setFirstVisibleIndex(0);
        handleAtTopStateChange(true);
      }

      expect(loaded[0]).toBe("remote");
      expect(activeId()).toBe("a");
    },
  );

  it("stays in copy order until a local copy", () => {
    enterCopyOrder();
    render().selection.setFirstVisibleIndex(1);
    receive("remote");
    expect(loaded).toEqual(["remote", "a", "b", "c"]);
    expect(activeId()).toBe("b");

    copy("local");
    expect(loaded[1]).toBe("remote");
    expect(activeId()).toBe("remote");
  });

  it("still follows the scroll after another card is deleted", () => {
    receive("remote");
    render().selection.selectAfterDelete("c");
    expect(activeId()).toBe("a");

    render().selection.setFirstVisibleIndex(2);
    expect(activeId()).toBe("b");
  });

  it("is the received card when there is no other", () => {
    stored = [];
    load();
    receive("remote");
    expect(activeId()).toBe("remote");
  });

  it("follows the scroll again after a received card", () => {
    receive("remote");
    render().selection.setFirstVisibleIndex(2);
    expect(activeId()).toBe("b");
  });

  it("is not taken into a multi-selection the user starts", () => {
    receive("remote");
    render().selection.toggleMultiSelected("c");
    expect(render().selection.multiIds).toEqual(["c"]);
  });
});

it("opens on the first card, whatever arrived while the shelf was closed", () => {
  show(false);
  receive("remote");
  show(true);
  expect(activeId()).toBe("remote");

  receive("remote 2");
  expect(activeId()).toBe("remote");
  show(false);
  show(true);
  expect(activeId()).toBe("remote 2");
});
