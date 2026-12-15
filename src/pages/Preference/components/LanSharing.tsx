import { Badge, Switch } from "antd";
import { type FC, useRef } from "react";
import { useTranslation } from "react-i18next";
import { lanSetEnabled } from "@/commands";
import { LanAlert } from "./LanAlert";
import { useLanDevices } from "./LanDevicesProvider";
import { LanFirewallModal } from "./LanFirewallModal";

/** The opt-in switch, this device's visible name and the one network alert. */
export const LanSharing: FC = () => {
  const { t } = useTranslation("preferences");
  const { status, alert, edit, pending } = useLanDevices();
  const switchRef = useRef<HTMLButtonElement>(null);
  if (!status) return null;

  const enabled = status.enabled;
  const ruleMissing = status.problem === "firewallRuleMissing";
  const allowing = pending === "firewall";
  const kind = status.deviceKind;
  const enableLabel = t("schema.settings.lan.enable.title");
  const enableDescription = t("schema.settings.lan.enable.description");

  async function changeEnabled(checked: boolean) {
    await edit("enable", async () => {
      await lanSetEnabled(checked);
    });
  }

  /** The switch is disabled while the dialog opens, so the dialog cannot return focus to it. */
  function focusSwitch() {
    switchRef.current?.focus();
  }

  return (
    <div className="p-4">
      <LanAlert />
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="font-medium">{enableLabel}</div>
          <p
            className="m-0 text-ant-secondary text-sm"
            id="lan-enable-description"
          >
            {enableDescription}
          </p>
        </div>
        <Switch
          aria-describedby="lan-enable-description"
          aria-label={enableLabel}
          checked={allowing || (enabled && !ruleMissing)}
          disabled={
            !status.available || alert?.blocksSwitch || pending !== null
          }
          loading={allowing || pending === "enable"}
          onChange={changeEnabled}
          ref={switchRef}
        />
      </div>
      {enabled ? (
        <div className="mt-4 flex items-center justify-between gap-4 border-ant-border-secondary border-t pt-4">
          <div className="min-w-0">
            <div className="font-medium">
              {t(`lanDevices.thisDevice.${kind}`)}
            </div>
            <div className="break-all text-ant-secondary text-sm">
              {t("lanDevices.visibleAs", { name: status.deviceName })}
            </div>
          </div>
          {status.listening && (!alert || alert.type === "info") ? (
            <Badge status="success" text={t("lanDevices.active")} />
          ) : null}
        </div>
      ) : null}
      <LanFirewallModal onClosed={focusSwitch} />
    </div>
  );
};
