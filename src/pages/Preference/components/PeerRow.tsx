import { Button, Popconfirm, Switch } from "antd";
import { type FC, useId } from "react";
import { useTranslation } from "react-i18next";
import { lanRemovePeer, lanSetAutoSend, lanSetReceive } from "@/commands";
import type { PairedDevice } from "@/types/lan";
import { cn } from "@/utils/cn";
import { getMessageApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { DeviceTile } from "./DeviceTile";
import { useLanDevices } from "./LanDevicesProvider";
import { needsPairingAgain } from "./lanPresentation";

/** One direction of the exchange with a peer: what it does and its switch. */
const DirectionSwitch: FC<{
  checked: boolean;
  disabled: boolean;
  hint: string;
  /** UnoCSS icon class. */
  icon: string;
  label: string;
  switchLabel: string;
  onChange: (checked: boolean) => void;
}> = (props) => {
  const { checked, disabled, hint, icon, label, switchLabel, onChange } = props;
  const hintId = useId();

  return (
    <div className="flex min-w-0 items-center gap-2.5 bg-ant-container px-4 py-3">
      <i
        aria-hidden="true"
        className={cn(icon, "shrink-0 text-base", {
          "text-ant-primary": checked,
          "text-ant-tertiary": !checked,
        })}
      />
      <div className="min-w-0 flex-1">
        <div className="text-sm leading-snug">{label}</div>
        <div className="text-ant-secondary text-xs leading-snug" id={hintId}>
          {hint}
        </div>
      </div>
      <Switch
        aria-describedby={hintId}
        aria-label={switchLabel}
        checked={checked}
        disabled={disabled}
        onChange={onChange}
        size="small"
      />
    </div>
  );
};

/** A paired device as a card: who it is, then what goes in each direction. */
export const PeerRow: FC<{
  peer: PairedDevice;
  dateFormat: Intl.DateTimeFormat;
}> = (props) => {
  const { peer, dateFormat } = props;
  const { t } = useTranslation(["preferences", "common"]);
  const { status, pending, edit, pairingTrigger } = useLanDevices();
  const enabled = status?.enabled ?? false;
  const kind = status?.deviceKind ?? (isMac ? "mac" : "pc");
  const online = enabled && peer.online;
  const removeLabel = t("lanDevices.remove");
  const cancelLabel = t("common:actions.cancel");

  const repair = needsPairingAgain(peer);
  const editable = enabled && status?.available === true && pending === null;

  async function changeReceive(checked: boolean) {
    await edit("receive", async () => {
      await lanSetReceive(peer.deviceId, checked);
    });
  }

  async function changeAutoSend(checked: boolean) {
    await edit("autoSend", async () => {
      await lanSetAutoSend(peer.deviceId, checked);
    });
  }

  async function remove() {
    const removed = await edit("remove", async () => {
      await lanRemovePeer(peer.deviceId);
    });
    if (removed) {
      void getMessageApi().success(
        t("lanDevices.removed", { name: peer.name }),
      );
    }
  }

  return (
    <div className="pb-3">
      <div className="overflow-hidden rounded-2 border border-ant-border-secondary bg-ant-container">
        <div className="flex items-center gap-3 px-4 py-3">
          <DeviceTile active={online} icon="i-lucide:monitor-smartphone" />
          <div className="min-w-0 flex-1">
            <div className="break-all font-medium">{peer.name}</div>
            <div className="text-ant-secondary text-xs">
              <span className={cn({ "text-ant-text": online })}>
                {t(online ? "lanDevices.online" : "lanDevices.offline")}
              </span>
              {" · "}
              {t("lanDevices.pairedOn", {
                date: dateFormat.format(new Date(peer.pairedAt)),
              })}
            </div>
          </div>
          <Popconfirm
            cancelText={cancelLabel}
            description={t("lanDevices.removeBody")}
            disabled={!editable}
            okButtonProps={{ danger: true }}
            okText={removeLabel}
            onConfirm={remove}
            placement="topRight"
            title={t("lanDevices.removeTitle", { name: peer.name })}
          >
            <Button
              aria-label={t("lanDevices.removeLabel", { name: peer.name })}
              className="text-ant-tertiary hover:text-ant-error"
              disabled={!editable}
              icon={<i className="i-lucide:trash-2 text-base" />}
              title={removeLabel}
              type="text"
            />
          </Popconfirm>
        </div>

        {repair ? (
          <div className="flex items-center justify-between gap-4 border-ant-border-secondary border-t bg-ant-warning-bg px-4 py-3">
            <p className="m-0 break-words text-sm">
              {t(`lanDevices.notRecognized.${kind}`, { name: peer.name })}
            </p>
            <Button {...pairingTrigger} size="small">
              {t("lanDevices.repair")}
            </Button>
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-px border-ant-border-secondary border-t bg-ant-border-secondary">
            <DirectionSwitch
              checked={peer.receiveEnabled}
              disabled={!editable}
              hint={t("lanDevices.receiveHint")}
              icon="i-lucide:arrow-down-to-line"
              label={t("lanDevices.receive")}
              onChange={changeReceive}
              switchLabel={t("lanDevices.receiveLabel", { name: peer.name })}
            />
            <DirectionSwitch
              checked={peer.autoSend}
              disabled={!editable}
              hint={t("lanDevices.autoSendHint")}
              icon="i-lucide:send"
              label={t("lanDevices.autoSend")}
              onChange={changeAutoSend}
              switchLabel={t("lanDevices.autoSendLabel", { name: peer.name })}
            />
          </div>
        )}
      </div>
    </div>
  );
};
