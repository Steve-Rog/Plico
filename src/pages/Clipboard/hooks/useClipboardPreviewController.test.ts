import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import { useClipboardPreviewController } from "./useClipboardPreviewController";

/** DOM listeners of the one component under test, and what it asked Rust. */
const host = vi.hoisted(() => {
  return {
    close: vi.fn(),
    isWinClipboardWindow: false,
    listeners: new Map<string, () => void>(),
    show: vi.fn(async () => {
      return {};
    }),
  };
});

vi.mock("react", async (importOriginal) => {
  return {
    ...(await importOriginal<typeof import("react")>()),
    useEffect() {},
    useRef<T>(current: T) {
      return { current };
    },
    useState<T>(initial: T) {
      return [initial, () => {}];
    },
  };
});

vi.mock("ahooks", () => {
  return {
    useEventListener(event: string, listener: () => void) {
      host.listeners.set(event, listener);
    },
  };
});

vi.mock("valtio", async (importOriginal) => {
  return {
    ...(await importOriginal<typeof import("valtio")>()),
    useSnapshot<T>(state: T) {
      return state;
    },
  };
});

vi.mock("@/commands", () => {
  return { showClipboardPreview: host.show };
});

vi.mock("@/hooks/useKeyboardEvent", () => {
  return { useKeyboardEvent() {} };
});

vi.mock("@/hooks/useTauriListen", () => {
  return { useTauriListen() {} };
});

vi.mock("@/stores/settings", () => {
  const preview = {
    hoverDelayMs: "ms500",
    hoverEnabled: false,
    spaceEnabled: true,
  };

  return { settingsState: { clipboard: { preview } } };
});

vi.mock("@/utils/is", () => {
  return {
    isWinClipboardWindow() {
      return host.isWinClipboardWindow;
    },
  };
});

vi.mock("@/utils/log", () => {
  return { log: { error() {}, warn() {} } };
});

vi.mock("./previewController", () => {
  return {
    clearHoverTimer() {},
    closeClipboardPreviewSilently: host.close,
    HOVER_DELAY_MS: {},
    HOVER_HIDE_BUFFER_MS: 0,
  };
});

const item = { id: "a" } as ClipboardItem;
const card = {
  getBoundingClientRect() {
    return { height: 100, left: 0, top: 0, width: 100 };
  },
} as HTMLDivElement;

/** Opens the preview with Space, then the page loses focus. */
const previewThenBlur = () => {
  const controller = useClipboardPreviewController({
    getActiveItem() {
      return item;
    },
    itemElementMapRef: { current: new Map([[item.id, card]]) },
    onHoverSelect() {},
  });

  controller.handlePreviewSpaceDown({
    preventDefault() {},
    repeat: false,
  } as KeyboardEvent);
  host.listeners.get("blur")?.();
};

describe("useClipboardPreviewController", () => {
  beforeEach(() => {
    vi.stubGlobal("window", {});
    vi.stubGlobal("document", {});
    host.close.mockClear();
    host.show.mockClear();
    host.listeners.clear();
  });

  it("keeps the preview when its window blurs the Windows shelf", () => {
    host.isWinClipboardWindow = true;
    previewThenBlur();

    expect(host.show).toHaveBeenCalledOnce();
    expect(host.close).not.toHaveBeenCalled();
  });

  it("closes the preview when the macOS shelf loses the keyboard", () => {
    host.isWinClipboardWindow = false;
    previewThenBlur();

    expect(host.close).toHaveBeenCalledWith("windowBlur");
  });
});
