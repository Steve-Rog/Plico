import {
  type EventCallback,
  listen,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TAURI_EVENT } from "@/constants/events";
import type { PasteStackStatus } from "@/types/clipboard";
import { useTauriSnapshot } from "./useTauriSnapshot";

const lifecycle = vi.hoisted(() => {
  return { mount: [] as Array<() => void>, unmount: [] as Array<() => void> };
});

vi.mock("ahooks", () => {
  return {
    useMount: (callback: () => void) => {
      lifecycle.mount.push(callback);
    },
    useUnmount: (callback: () => void) => {
      lifecycle.unmount.push(callback);
    },
  };
});

vi.mock("react", () => {
  return {
    useRef: <T>(current: T) => {
      return { current };
    },
  };
});

vi.mock("@tauri-apps/api/event", () => {
  return { listen: vi.fn<typeof listen<PasteStackStatus>>() };
});

vi.mock("@/utils/log", () => {
  return { log: { error: vi.fn() } };
});

const EVENT = TAURI_EVENT.PASTE_STACK_UPDATED;
const INITIAL: PasteStackStatus = { active: false, count: 0 };
const NEWER: PasteStackStatus = { active: true, count: 2 };

beforeEach(() => {
  lifecycle.mount.length = 0;
  lifecycle.unmount.length = 0;
  vi.resetAllMocks();
});

describe("useTauriSnapshot", () => {
  it("applies the initial snapshot and then follows events", async () => {
    const read = vi.fn(async () => {
      return INITIAL;
    });
    const apply = vi.fn();
    const unlisten = vi.fn();
    vi.mocked(listen<PasteStackStatus>).mockResolvedValue(unlisten);

    useTauriSnapshot(EVENT, read, apply);
    lifecycle.mount.forEach((mount) => {
      mount();
    });

    await vi.waitFor(() => {
      expect(apply).toHaveBeenCalledWith(INITIAL, "initial");
    });
    sendUpdate();
    expect(apply).toHaveBeenLastCalledWith(NEWER, "event");

    lifecycle.unmount.forEach((unmount) => {
      unmount();
    });
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("discards the first read if an event arrives while it is pending", async () => {
    const initial = deferred<PasteStackStatus>();
    const apply = vi.fn();
    vi.mocked(listen<PasteStackStatus>).mockResolvedValue(vi.fn());

    useTauriSnapshot(
      EVENT,
      () => {
        return initial.promise;
      },
      apply,
    );
    lifecycle.mount.forEach((mount) => {
      mount();
    });

    sendUpdate();
    initial.resolve(INITIAL);
    await initial.promise;

    expect(apply.mock.calls).toEqual([[NEWER, "event"]]);
  });

  it("cleans up a pending registration without reading after unmount", async () => {
    const registration = deferred<UnlistenFn>();
    const read = vi.fn(async () => {
      return INITIAL;
    });
    const apply = vi.fn();
    const unlisten = vi.fn();
    vi.mocked(listen<PasteStackStatus>).mockReturnValue(registration.promise);

    useTauriSnapshot(EVENT, read, apply, { waitForListener: true });
    lifecycle.mount.forEach((mount) => {
      mount();
    });
    expect(read).not.toHaveBeenCalled();

    lifecycle.unmount.forEach((unmount) => {
      unmount();
    });
    sendUpdate();
    registration.resolve(unlisten);
    await registration.promise;

    expect(unlisten).toHaveBeenCalledOnce();
    expect(read).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();
  });
});

function sendUpdate() {
  const callback: EventCallback<PasteStackStatus> = vi.mocked(
    listen<PasteStackStatus>,
  ).mock.calls[0][1];
  callback({ event: EVENT, id: 1, payload: NEWER });
}

/** Lets the test resolve a command or subscription at a specific point in its lifecycle. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((settle) => {
    resolve = settle;
  });
  return { promise, resolve };
}
