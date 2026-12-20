import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useShelfSettled } from "./useShelfSettled";

const host = vi.hoisted(() => {
  return {
    isVisible: vi.fn<() => Promise<boolean>>(),
    mount: vi.fn(),
  };
});

vi.mock("@tauri-apps/api/webviewWindow", () => {
  return {
    getCurrentWebviewWindow() {
      return { isVisible: host.isVisible };
    },
  };
});

vi.mock("ahooks", () => {
  return {
    useMount(callback: () => void) {
      host.mount.mockImplementation(callback);
    },
    useUnmount() {},
  };
});

vi.mock("react", () => {
  return {
    useRef<T>(current: T) {
      return { current };
    },
    useState<T>(initial: T) {
      return [initial, vi.fn()];
    },
  };
});

vi.mock("@/hooks/useTauriListen", () => {
  return { useTauriListen() {} };
});

vi.mock("@/utils/log", () => {
  return { log: { warn: vi.fn() } };
});

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("window", globalThis);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("keeps the active slide's release callback when startup visibility arrives late", async () => {
  let resolveVisibility!: (visible: boolean) => void;
  const visibility = new Promise<boolean>((resolve) => {
    resolveVisibility = resolve;
  });
  host.isVisible.mockReturnValueOnce(visibility);
  const releaseUpdates = vi.fn();

  const { settleLater } = useShelfSettled();
  host.mount();
  settleLater(releaseUpdates);

  await vi.advanceTimersByTimeAsync(200);
  resolveVisibility(true);
  await vi.advanceTimersByTimeAsync(200);

  expect(releaseUpdates).toHaveBeenCalledTimes(1);
});
