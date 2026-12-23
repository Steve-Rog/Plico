import { Switch } from "antd";
import { type FC, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { lanSetAllowSensitive, lanSetEnabled } from "@/commands";
import { cn } from "@/utils/cn";
import { DeviceTile } from "./DeviceTile";
import { LanAlert } from "./LanAlert";
import { useLanDevices } from "./LanDevicesProvider";
import { LanFirewallModal } from "./LanFirewallModal";

/** This device on the network: the opt-in switches, its visible name and the one network alert. */
export const LanSharing: FC = () => {
  const { t } = useTranslation("preferences");
  const { status, alert, edit, pending, refused } = useLanDevices();
  const alertRef = useRef<HTMLDivElement>(null);
  const switchRef = useRef<HTMLButtonElement>(null);

  // The paired devices below share this alert: a refusal there brings it into view.
  useEffect(() => {
    if (!refused) return;

    alertRef.current?.scrollIntoView({ block: "nearest" });
  }, [refused]);

  if (!status) return null;

  const enabled = status.enabled;
  const ruleMissing = status.problem === "firewallRuleMissing";
  const allowing = pending === "firewall";
  const kind = status.deviceKind;
  const active =
    enabled && status.listening && (!alert || alert.type === "info");
  const enableLabel = t("schema.settings.lan.enable.title");
  const enableDescription = t("schema.settings.lan.enable.description");
  const sensitiveLabel = t("schema.settings.lan.allowSensitive.title");

  async function changeEnabled(checked: boolean) {
    await edit("enable", async () => {
      await lanSetEnabled(checked);
    });
  }

  async function changeAllowSensitive(checked: boolean) {
    await edit("sensitive", async () => {
      await lanSetAllowSensitive(checked);
    });
  }

  /** The switch is disabled while the dialog opens, so the dialog cannot return focus to it. */
  function focusSwitch() {
    switchRef.current?.focus();
  }

  return (
    <>
      <div className={cn({ "px-4 pt-4": alert !== null })} ref={alertRef}>
        <LanAlert />
      </div>
      <div className="flex items-center gap-4 p-4">
        <DeviceTile
          active={active}
          icon={kind === "mac" ? "i-lucide:laptop" : "i-lucide:monitor"}
        />
        <div className="min-w-0 flex-1">
          <div className="font-medium">{enableLabel}</div>
          <p
            className="m-0 text-ant-secondary text-xs"
            id="lan-enable-description"
          >
            {enableDescription}
          </p>
          {enabled ? (
            <div className="mt-1 break-all text-xs">
              <span className={cn({ "text-ant-text": active })}>
                {t(`lanDevices.thisDevice.${kind}`)}
              </span>
              <span className="text-ant-secondary">
                {" · "}
                {t("lanDevices.visibleAs", { name: status.deviceName })}
              </span>
            </div>
          ) : null}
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
        <div className="flex items-center gap-4 border-ant-border-secondary border-t p-4">
          <span
            aria-hidden="true"
            className="flex w-11 shrink-0 justify-center text-ant-tertiary"
          >
            <i className="i-lucide:key-round text-lg" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="font-medium">{sensitiveLabel}</div>
            <p
              className="m-0 text-ant-secondary text-xs"
              id="lan-sensitive-description"
            >
              {t("schema.settings.lan.allowSensitive.description")}
            </p>
          </div>
          <Switch
            aria-describedby="lan-sensitive-description"
            aria-label={sensitiveLabel}
            checked={status.allowSensitive}
            disabled={pending !== null}
            loading={pending === "sensitive"}
            onChange={changeAllowSensitive}
          />
        </div>
      ) : null}
      <LanFirewallModal onClosed={focusSwitch} />
    </>
  );
};
