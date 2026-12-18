import { Badge, Button, Popconfirm, Switch } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { lanRemovePeer, lanSetAutoSend, lanSetReceive } from "@/commands";
import type { PairedDevice } from "@/types/lan";
import { getMessageApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { useLanDevices } from "./LanDevicesProvider";
import { needsPairingAgain } from "./lanPresentation";

/** Renders a saved peer with its sharing switches and removal action. */
export const PeerRow: FC<{
  peer: PairedDevice;
  dateFormat: Intl.DateTimeFormat;
}> = (props) => {
  const { peer, dateFormat } = props;
  const { t } = useTranslation(["preferences", "common"]);
  const { status, pending, edit, pairingTrigger } = useLanDevices();
  const enabled = status?.enabled ?? false;
  const kind = status?.deviceKind ?? (isMac ? "mac" : "pc");
  const removeLabel = t("lanDevices.remove");
  const cancelLabel = t("common:actions.cancel");

  const repair = needsPairingAgain(peer);
  const editable = enabled && status?.available && pending === null;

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
    <div className="flex flex-wrap items-center gap-3 border-ant-border-secondary border-b px-4 py-3">
      <i
        aria-hidden="true"
        className="i-lucide:monitor-smartphone shrink-0 text-ant-secondary text-lg"
      />
      <div className="min-w-0 flex-1">
        <div className="break-all font-medium">{peer.name}</div>
        <div className="flex flex-wrap items-center gap-x-2 text-ant-secondary text-xs">
          <Badge status={enabled && peer.online ? "success" : "default"} />
          {t(
            enabled && peer.online ? "lanDevices.online" : "lanDevices.offline",
          )}
          <span>·</span>
          {t("lanDevices.pairedOn", {
            date: dateFormat.format(new Date(peer.pairedAt)),
          })}
        </div>
        {repair ? (
          <p className="m-0 break-all text-ant-secondary text-xs">
            {t(`lanDevices.notRecognized.${kind}`, { name: peer.name })}
          </p>
        ) : null}
      </div>
      {repair ? (
        <Button {...pairingTrigger} size="small">
          {t("lanDevices.repair")}
        </Button>
      ) : (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
          <div className="flex items-center gap-2">
            {t("lanDevices.receive")}
            <Switch
              aria-label={t("lanDevices.receiveLabel", { name: peer.name })}
              checked={peer.receiveEnabled}
              disabled={!editable}
              onChange={changeReceive}
              size="small"
            />
          </div>
          <div className="flex items-center gap-2">
            {t("lanDevices.autoSend")}
            <Switch
              aria-label={t("lanDevices.autoSendLabel", { name: peer.name })}
              checked={peer.autoSend}
              disabled={!editable}
              onChange={changeAutoSend}
              size="small"
            />
          </div>
        </div>
      )}
      <Popconfirm
        cancelText={cancelLabel}
        description={t("lanDevices.removeBody")}
        disabled={!editable}
        okButtonProps={{ danger: true }}
        okText={removeLabel}
        onConfirm={remove}
        title={t("lanDevices.removeTitle", { name: peer.name })}
      >
        <Button
          aria-label={t("lanDevices.removeLabel", { name: peer.name })}
          danger
          disabled={!editable}
          size="small"
          type="text"
        >
          {removeLabel}
        </Button>
      </Popconfirm>
    </div>
  );
};
