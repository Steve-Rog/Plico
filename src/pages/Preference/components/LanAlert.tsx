import { Alert, Button } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { lanOpenLocalNetworkSettings, lanRestart } from "@/commands";
import { isMac } from "@/utils/is";
import { useLanDevices } from "./LanDevicesProvider";

/** Shows the highest-priority LAN issue and the actions available for it. */
export const LanAlert: FC = () => {
  const { t } = useTranslation("preferences");
  const {
    alert,
    allowFirewall,
    confirmReset,
    edit,
    explainFirewall,
    pending,
    showError,
  } = useLanDevices();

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
  const busy = pending !== null;
  const body = t(`lanDevices.alerts.${code}.body`, { defaultValue: "" });
  const actions = renderActions();

  /** The buttons of this problem; none when the user can only read it. */
  function renderActions() {
    switch (code) {
      case "firewallRuleMissing":
        return (
          <Button disabled={busy} onClick={explainFirewall} size="small">
            {t("lanDevices.firewall.continue")}
          </Button>
        );
      case "firewallDeclined":
        return (
          <Button disabled={busy} onClick={allowFirewall} size="small">
            {t("lanDevices.retry")}
          </Button>
        );
      case "inboundBlocked":
      case "localNetworkDenied":
      case "notListening":
        return (
          <>
            {code === "localNetworkDenied" && isMac ? (
              <Button onClick={openSettings} size="small">
                {t("lanDevices.openSettings")}
              </Button>
            ) : null}
            <Button
              disabled={busy}
              loading={pending === "restart"}
              onClick={retry}
              size="small"
            >
              {t("lanDevices.retry")}
            </Button>
          </>
        );
      case "peerStoreUnreadable":
        return (
          <Button danger disabled={busy} onClick={confirmReset} size="small">
            {t("lanDevices.reset")}
          </Button>
        );
      default:
        return null;
    }
  }

  return (
    <Alert
      className="mb-4"
      description={
        body || actions ? (
          <>
            {body}
            {actions ? (
              <div className="mt-2 flex flex-wrap gap-2">{actions}</div>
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
