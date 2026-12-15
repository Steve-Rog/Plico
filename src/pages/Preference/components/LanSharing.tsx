import { Badge, Switch } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { lanSetEnabled } from "@/commands";
import { LanAlert } from "./LanAlert";
import { useLanDevices } from "./LanDevicesProvider";

/** The opt-in switch, this device's visible name and the one network alert. */
export const LanSharing: FC = () => {
  const { t } = useTranslation("preferences");
  const { status, alert, edit, pending } = useLanDevices();
  if (!status) return null;

  const enabled = status.enabled;
  const kind = status.deviceKind;
  const enableLabel = t("schema.settings.lan.enable.title");
  const enableDescription = t("schema.settings.lan.enable.description");

  async function changeEnabled(checked: boolean) {
    await edit("enable", async () => {
      await lanSetEnabled(checked);
    });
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
          checked={enabled && alert?.code !== "firewallRuleMissing"}
          disabled={
            !status.available || alert?.blocksSwitch || pending !== null
          }
          loading={pending === "enable"}
          onChange={changeEnabled}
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
    </div>
  );
};
