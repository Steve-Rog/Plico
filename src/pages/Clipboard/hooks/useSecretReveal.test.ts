import { beforeEach, describe, expect, it, vi } from "vitest";
import { useSecretReveal } from "./useSecretReveal";

/** Listeners and state of the one hook under test, and Rust's pending answer. */
const host = vi.hoisted(() => {
  return {
    answer: (_text: string) => {},
    isWinClipboardWindow: false,
    keyup: (_event: { code: string; key: string }) => {},
    listeners: new Map<string, () => void>(),
    read: vi.fn(),
    revealed: null as unknown,
    visibility: (_event: { payload: object }) => {},
  };
});

vi.mock("react", async (importOriginal) => {
  return {
    ...(await importOriginal<typeof import("react")>()),
    useEffect() {},
    useRef<T>(current: T) {
      return { current };
    },
    useState() {
      return [
        null,
        (next: unknown) => {
          host.revealed = next;
        },
      ];
    },
  };
});

vi.mock("ahooks", () => {
  return {
    useEventListener(event: string, listener: () => void) {
      host.listeners.set(event, listener);
    },
    useUnmount() {},
  };
});

vi.mock("@/commands", () => {
  return { readSensitiveClipboardItem: host.read };
});

vi.mock("@/hooks/useKeyboardEvent", () => {
  return {
    useKeyboardEvent(_type: string, listener: typeof host.keyup) {
      host.keyup = listener;
    },
  };
});

vi.mock("@/hooks/useTauriListen", () => {
  return {
    useTauriListen(_event: string, listener: typeof host.visibility) {
      host.visibility = listener;
    },
  };
});

vi.mock("@/utils/is", () => {
  return {
    isWinClipboardWindow() {
      return host.isWinClipboardWindow;
    },
  };
});

const SHOWN = { itemId: "a", text: "fake" };
const hideShelf = () => {
  host.visibility({ payload: { label: "clipboard", visible: false } });
};
const releaseSpace = () => {
  host.keyup({ code: "Space", key: " " });
};

describe("useSecretReveal", () => {
  beforeEach(() => {
    vi.stubGlobal("window", {});
    host.isWinClipboardWindow = false;
    host.revealed = null;
    host.listeners.clear();
    host.read.mockReset().mockImplementation(() => {
      return new Promise<string>((resolve) => {
        host.answer = resolve;
      });
    });
  });

  it.each([
    ["Space goes up", releaseSpace],
    ["the shelf hides", hideShelf],
    [
      "the button is let go",
      () => {
        return host.listeners.get("pointerup")?.();
      },
    ],
    [
      "the press is cancelled",
      () => {
        return host.listeners.get("pointercancel")?.();
      },
    ],
    [
      "the shelf loses the keyboard",
      () => {
        return host.listeners.get("blur")?.();
      },
    ],
  ])("drops the text when %s", async (_name, letGo) => {
    const { reveal } = useSecretReveal({ activeItemId: "a" });
    const reading = reveal("a");
    host.answer("fake");
    await reading;
    expect(host.revealed).toEqual(SHOWN);

    letGo();
    expect(host.revealed).toBeNull();
  });

  it("ignores an answer that comes after the release", async () => {
    const { reveal } = useSecretReveal({ activeItemId: "a" });
    const reading = reveal("a");
    releaseSpace();
    host.answer("fake");
    await reading;

    expect(host.revealed).toBeNull();
  });

  it("reads once while held", () => {
    const { reveal } = useSecretReveal({ activeItemId: "a" });
    void reveal("a");
    void reveal("a");

    expect(host.read).toHaveBeenCalledTimes(1);
  });

  it("keeps the text on a blur of the Windows shelf, which never has the focus", async () => {
    host.isWinClipboardWindow = true;
    const { reveal } = useSecretReveal({ activeItemId: "a" });
    const reading = reveal("a");
    host.answer("fake");
    await reading;
    host.listeners.get("blur")?.();

    expect(host.revealed).toEqual(SHOWN);
  });
});
