import type { FC, ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, expect, it, vi } from "vitest";
import type { DeviceId, SendReport, SendResult } from "@/types/lan";
import { useSendToDevice } from "./useSendToDevice";

interface Toast {
  content: string | ReactElement<{ action: string | null; onAction(): void }>;
  duration?: number;
  key: string;
  type: string;
}

const commands = vi.hoisted(() => {
  return { lanSendItem: vi.fn(), openPreferenceWithHighlight: vi.fn() };
});
const message = vi.hoisted(() => {
  return { destroy: vi.fn(), open: vi.fn<(toast: unknown) => void>() };
});

vi.mock("@/commands", () => {
  return commands;
});

vi.mock("@/utils/feedback", () => {
  return {
    getMessageApi() {
      return message;
    },
  };
});

vi.mock("react-i18next", () => {
  return {
    useTranslation() {
      return {
        t(key: string, values?: { name: string }) {
          return values ? `${key} ${values.name}` : key;
        },
      };
    },
  };
});

const device = { id: "synthetic-device" as DeviceId, name: "PC & Mac" };
const key = "send:card:synthetic-device";

const report = (result: SendResult, toast = true): SendReport => {
  const problem =
    result === "delivered" ? null : { body: "body", title: "title" };

  return { problem, result, toast };
};

type Hook = ReturnType<typeof useSendToDevice>;

const Probe: FC<{ onHook: (hook: Hook) => void }> = (props) => {
  const { onHook } = props;

  onHook(useSendToDevice());

  return null;
};

/** Runs the hook once outside a browser; its functions stay usable after the render. */
const renderHook = () => {
  const hooks: Hook[] = [];
  const collect = (hook: Hook) => {
    hooks.push(hook);
  };
  renderToStaticMarkup(<Probe onHook={collect} />);

  return hooks[0];
};

const toasts = () => {
  return message.open.mock.calls.map(([toast]) => {
    return toast as Toast;
  });
};

const lastToast = () => {
  const all = toasts();

  return all[all.length - 1];
};

const lastAction = () => {
  const { content } = lastToast();

  return typeof content === "string" ? null : content.props;
};

beforeEach(() => {
  vi.clearAllMocks();
});

it("replaces the sending toast with the outcome", async () => {
  commands.lanSendItem.mockResolvedValue(report("delivered"));

  await renderHook().sendToDevice("card", device);

  expect(commands.lanSendItem).toHaveBeenCalledWith("card", device);
  expect(toasts()).toEqual([
    {
      content: "send.sending PC & Mac",
      duration: 0,
      key,
      type: "loading",
    },
    { content: "send.sent PC & Mac", key, type: "success" },
  ]);
});

it.each<[SendResult, string | null, string]>([
  ["offline", "retry", "warning"],
  ["busy", "retry", "info"],
  ["failed", "retry", "warning"],
  ["notPaired", "repair", "warning"],
  ["unconfirmed", null, "info"],
  ["cancelled", null, "info"],
  ["receiveOff", null, "warning"],
  ["refused", null, "warning"],
  ["refusedSensitive", null, "warning"],
  ["incompatible", null, "warning"],
  ["sensitive", null, "error"],
  ["protected", null, "error"],
  ["tooLarge", null, "error"],
])("%s offers %s", async (result, action, type) => {
  commands.lanSendItem.mockResolvedValue(report(result));

  await renderHook().sendToDevice("card", device);

  expect(lastToast()).toMatchObject({ duration: 6, key, type });
  expect(lastAction()?.action).toBe(action);
});

it("sends again from the toast and opens Devices to pair again", async () => {
  commands.lanSendItem.mockResolvedValueOnce(report("offline"));
  commands.lanSendItem.mockResolvedValueOnce(report("notPaired"));
  const { sendToDevice } = renderHook();

  await sendToDevice("card", device);
  lastAction()?.onAction();
  await vi.waitFor(() => {
    expect(lastAction()?.action).toBe("repair");
  });
  expect(commands.lanSendItem).toHaveBeenCalledTimes(2);

  lastAction()?.onAction();
  expect(commands.openPreferenceWithHighlight).toHaveBeenCalledWith("lan.add");
  expect(commands.lanSendItem).toHaveBeenCalledTimes(2);
});

it("leaves no toast when Rust told the outcome or the command failed", async () => {
  commands.lanSendItem.mockResolvedValueOnce(report("offline", false));
  commands.lanSendItem.mockRejectedValueOnce(new Error("synthetic"));
  const { sendToDevice } = renderHook();

  for (const sends of [1, 2]) {
    await sendToDevice("card", device);

    expect(message.open).toHaveBeenCalledTimes(sends);
    expect(message.destroy).toHaveBeenCalledTimes(sends);
    expect(message.destroy).toHaveBeenLastCalledWith(key);
  }
});

it("ignores a second send of the same card to the same device", async () => {
  let finish = (_report: SendReport) => {};
  commands.lanSendItem.mockReturnValueOnce(
    new Promise<SendReport>((resolve) => {
      finish = resolve;
    }),
  );
  const { sendToDevice } = renderHook();

  const first = sendToDevice("card", device);
  await sendToDevice("card", device);
  expect(commands.lanSendItem).toHaveBeenCalledTimes(1);

  finish(report("delivered"));
  await first;
  commands.lanSendItem.mockResolvedValueOnce(report("delivered"));
  await sendToDevice("card", device);
  expect(commands.lanSendItem).toHaveBeenCalledTimes(2);
});
