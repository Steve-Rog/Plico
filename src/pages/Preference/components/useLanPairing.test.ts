import { beforeEach, describe, expect, it, vi } from "vitest";
import { lanPairCancel, lanPairOpen } from "@/commands";
import type { PairingState } from "@/types/lan";
import { useLanPairing } from "./useLanPairing";

type Effect = () => void;

interface HookRender {
  refs: Array<{ current: unknown }>;
  state: unknown[];
  refIndex: number;
  stateIndex: number;
  mount: Effect;
  unmount: Effect;
}

const renderer = vi.hoisted(() => {
  return { current: null as HookRender | null };
});

vi.mock("react", () => {
  return {
    useRef<T>(current: T) {
      const render = currentRender();
      const index = render.refIndex++;
      render.refs[index] ??= { current };

      return render.refs[index];
    },
    useState<T>(initial: T) {
      const render = currentRender();
      const index = render.stateIndex++;
      if (index >= render.state.length) render.state[index] = initial;

      function setState(next: T | ((previous: T) => T)) {
        render.state[index] =
          typeof next === "function"
            ? (next as (previous: T) => T)(render.state[index] as T)
            : next;
      }

      return [render.state[index], setState];
    },
  };
});

vi.mock("ahooks", () => {
  return {
    useMount(effect: Effect) {
      currentRender().mount = effect;
    },
    useUnmount(effect: Effect) {
      currentRender().unmount = effect;
    },
  };
});

vi.mock("@/commands", () => {
  return { lanPairCancel: vi.fn(), lanPairOpen: vi.fn() };
});

const opened: PairingState = {
  candidates: [],
  expiresAt: "2026-01-01T00:02:00Z",
  state: "open",
};
const closed: PairingState = { state: "closed" };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(lanPairCancel).mockResolvedValue(closed);
});

describe("LAN pairing window ownership", () => {
  it("keeps an event that arrives before the open command returns", async () => {
    const opening = deferred<PairingState>();
    vi.mocked(lanPairOpen).mockReturnValue(opening.promise);
    const host = renderPairing();
    const pairing = host.mount();
    pairing.open();

    await vi.waitFor(() => {
      expect(lanPairOpen).toHaveBeenCalledOnce();
    });
    const waiting: PairingState = { name: "Test PC", state: "waitingAccept" };
    pairing.receiveSnapshot(waiting);
    opening.resolve(opened);

    await vi.waitFor(() => {
      const view = host.render();
      expect(view.pending).toBe(false);
      expect(view.session?.snapshot).toEqual(waiting);
    });
  });

  it("disables opening during cleanup and cancels an open that finishes after dismissal", async () => {
    const opening = deferred<PairingState>();
    const cancellation = deferred<PairingState>();
    vi.mocked(lanPairOpen)
      .mockReturnValueOnce(opening.promise)
      .mockResolvedValueOnce(opened);
    vi.mocked(lanPairCancel).mockReturnValue(cancellation.promise);
    const host = renderPairing();
    const pairing = host.mount();
    pairing.open();

    await vi.waitFor(() => {
      expect(lanPairOpen).toHaveBeenCalledOnce();
    });
    expect(host.render().closing).toBe(false);
    pairing.close();

    expect(host.render().session).toBeNull();
    expect(host.render().closing).toBe(true);
    expect(lanPairCancel).not.toHaveBeenCalled();
    opening.resolve(opened);

    await vi.waitFor(() => {
      expect(lanPairCancel).toHaveBeenCalledOnce();
    });
    pairing.open();
    expect(lanPairOpen).toHaveBeenCalledOnce();
    cancellation.resolve(closed);

    await vi.waitFor(() => {
      const view = host.render();
      expect(view.closing).toBe(false);
      expect(view.pending).toBe(false);
      expect(view.session).toBeNull();
    });
    pairing.open();
    await vi.waitFor(() => {
      expect(host.render().session?.snapshot).toEqual(opened);
    });
  });

  it("cancels a pairing window whose open finishes after unmount", async () => {
    const opening = deferred<PairingState>();
    vi.mocked(lanPairOpen).mockReturnValue(opening.promise);
    const host = renderPairing();
    host.mount().open();

    await vi.waitFor(() => {
      expect(lanPairOpen).toHaveBeenCalledOnce();
    });
    host.unmount();

    expect(lanPairCancel).not.toHaveBeenCalled();
    opening.resolve(opened);
    await vi.waitFor(() => {
      expect(lanPairCancel).toHaveBeenCalledOnce();
    });
    expect(host.render().session).toBeNull();
    expect(host.showError).not.toHaveBeenCalled();
  });

  it("leaves the dialog closed and available after a rejected open", async () => {
    const error = new Error("Pairing unavailable");
    vi.mocked(lanPairOpen)
      .mockRejectedValueOnce(error)
      .mockResolvedValueOnce(opened);
    const host = renderPairing();
    const pairing = host.mount();
    pairing.open();

    await vi.waitFor(() => {
      expect(host.showError).toHaveBeenCalledExactlyOnceWith(error);
      expect(host.render().pending).toBe(false);
      expect(host.render().session).toBeNull();
    });
    pairing.open();
    await vi.waitFor(() => {
      expect(host.render().session?.snapshot).toEqual(opened);
    });
  });

  it("waits for the previous section to close its pairing window before opening again", async () => {
    const opening = deferred<PairingState>();
    const cancellation = deferred<PairingState>();
    vi.mocked(lanPairOpen)
      .mockReturnValueOnce(opening.promise)
      .mockResolvedValueOnce(opened);
    vi.mocked(lanPairCancel).mockReturnValue(cancellation.promise);
    const first = renderPairing();
    first.mount().open();

    await vi.waitFor(() => {
      expect(lanPairOpen).toHaveBeenCalledOnce();
    });
    first.unmount();
    const second = renderPairing();
    const pairing = second.mount();
    pairing.open();
    opening.resolve(opened);

    await vi.waitFor(() => {
      expect(lanPairCancel).toHaveBeenCalledOnce();
    });
    pairing.receiveSnapshot(closed);
    expect(lanPairOpen).toHaveBeenCalledOnce();
    expect(second.render().session).toBeNull();
    cancellation.resolve(closed);

    await vi.waitFor(() => {
      expect(lanPairOpen).toHaveBeenCalledTimes(2);
      expect(second.render().session?.snapshot).toEqual(opened);
    });
  });

  it("clears command state after effects remount with the same refs", async () => {
    vi.mocked(lanPairOpen).mockResolvedValue(opened);
    const host = renderPairing();
    const pairing = host.mount();
    pairing.open();
    await vi.waitFor(() => {
      expect(host.render().session?.snapshot).toEqual(opened);
    });
    host.unmount();
    const refreshed = host.mount();
    expect(refreshed.session).toBeNull();

    await vi.waitFor(() => {
      expect(host.render().closing).toBe(false);
    });
    refreshed.open();
    await vi.waitFor(() => {
      const view = host.render();
      expect(view.session?.snapshot).toEqual(opened);
      expect(view.pending).toBe(false);
    });
  });
});

function currentRender() {
  if (!renderer.current) throw new Error("Hook called outside the test render");

  return renderer.current;
}

/** Keeps React slots across renders and lets each test drive the mount effects. */
function renderPairing() {
  const showError = vi.fn();
  const host: HookRender = {
    mount: vi.fn(),
    refIndex: 0,
    refs: [],
    state: [],
    stateIndex: 0,
    unmount: vi.fn(),
  };

  function render() {
    host.refIndex = 0;
    host.stateIndex = 0;
    renderer.current = host;
    // biome-ignore lint/correctness/useHookAtTopLevel: The React mock supplies the test's hook slots.
    const result = useLanPairing(showError);
    renderer.current = null;
    return result;
  }

  return {
    mount() {
      render();
      host.mount();
      return render();
    },
    render,
    showError,
    unmount() {
      host.unmount();
    },
  };
}

/** Lets the test settle a Rust command at a specific point in its lifecycle. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((resolvePromise) => {
    resolve = resolvePromise;
  });

  return { promise, resolve };
}
