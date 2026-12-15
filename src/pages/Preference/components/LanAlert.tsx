import { Alert, Button } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { lanOpenLocalNetworkSettings, lanRestart } from "@/commands";
import { isMac } from "@/utils/is";
import { useLanDevices } from "./LanDevicesProvider";

/** Shows the highest-priority LAN issue and the actions available for it. */
export const LanAlert: FC = () => {
  const { t } = useTranslation("preferences");
  const { alert, confirmReset, edit, pending, showError } = useLanDevices();

  async function retry() {
    await edit("restart", lanRestart);
  }

  async function openSettings() {
    try {
      await lanOpenLocalNetworkSettings();
    } catch (error) {
      showError(error);
    }
  }

  if (!alert) return null;

  const code = alert.code;
  const canRetry = code === "notListening" || code === "localNetworkDenied";
  const body = t(`lanDevices.alerts.${code}.body`, { defaultValue: "" });
  const hasAction = canRetry || code === "peerStoreUnreadable";

  return (
    <Alert
      className="mb-4"
      description={
        body || hasAction ? (
          <>
            {body}
            {hasAction ? (
              <div className="mt-2 flex flex-wrap gap-2">
                {code === "localNetworkDenied" && isMac ? (
                  <Button onClick={openSettings} size="small">
                    {t("lanDevices.openSettings")}
                  </Button>
                ) : null}
                {canRetry ? (
                  <Button
                    disabled={pending !== null}
                    loading={pending === "restart"}
                    onClick={retry}
                    size="small"
                  >
                    {t("lanDevices.retry")}
                  </Button>
                ) : (
                  <Button
                    danger
                    disabled={pending !== null}
                    onClick={confirmReset}
                    size="small"
                  >
                    {t("lanDevices.reset")}
                  </Button>
                )}
              </div>
            ) : null}
          </>
        ) : (
          void 0
        )
      }
      showIcon
      title={t(`lanDevices.alerts.${code}.title`)}
      type={alert.type}
    />
  );
};
