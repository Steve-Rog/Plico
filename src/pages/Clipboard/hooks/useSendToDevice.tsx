import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { lanSendItem, openPreferenceWithHighlight } from "@/commands";
import type { SendDevice } from "@/types/lan";
import { getMessageApi } from "@/utils/feedback";
import SendProblem from "../components/SendProblem";
import { resolveSendToastAction, resolveSendToastType } from "../lib/sendToast";

const PAIRED_DEVICES_SETTING_ID = "lan.add";

/** Seconds: a problem has two lines and maybe a button. */
const PROBLEM_DURATION = 6;

/** antd tints its info icon with the theme accent, which reads as an error here. */
const INFO_ICON = (
  <span className="i-lucide:info block size-4 text-ant-secondary" />
);

/**
 * "Send to" from the card menu. One toast per card and device follows the send from start to
 * outcome; once the shelf closed Rust tells the outcome instead, and the toast only goes away.
 */
export const useSendToDevice = () => {
  const { t } = useTranslation("clipboard");
  const sending = useRef(new Set<string>());

  /**
   * Opens Preferences on the paired devices.
   */
  const openDevices = async () => {
    try {
      await openPreferenceWithHighlight(PAIRED_DEVICES_SETTING_ID);
    } catch {
      // `call` already reported the reason.
    }
  };

  const sendToDevice = async (itemId: string, device: SendDevice) => {
    const key = `send:${itemId}:${device.id}`;
    if (sending.current.has(key)) return;

    const message = getMessageApi();

    sending.current.add(key);
    message.open({
      content: t("send.sending", { name: device.name }),
      duration: 0,
      key,
      type: "loading",
    });

    try {
      const { problem, result, toast } = await lanSendItem(itemId, device);

      if (!toast) {
        message.destroy(key);
        return;
      }

      const type = resolveSendToastType(result);
      if (!problem) {
        message.open({
          content: t("send.sent", { name: device.name }),
          key,
          type,
        });
        return;
      }

      const action = resolveSendToastAction(result);
      const handleAction = () => {
        message.destroy(key);

        if (action === "repair") void openDevices();
        else void sendToDevice(itemId, device);
      };

      message.open({
        content: (
          <SendProblem
            action={action}
            onAction={handleAction}
            problem={problem}
          />
        ),
        duration: PROBLEM_DURATION,
        icon: type === "info" ? INFO_ICON : void 0,
        key,
        type,
      });
    } catch {
      // `call` already reported the reason.
      message.destroy(key);
    } finally {
      sending.current.delete(key);
    }
  };

  return { openDevices, sendToDevice };
};
