import { Checkbox, type CheckboxProps, Modal } from "antd";
import { type FC, useState } from "react";
import { useTranslation } from "react-i18next";
import { lanResetTrust } from "@/commands";
import { useLanDevices } from "./LanDevicesProvider";

/**
 * Confirms forgetting every pairing. On Windows it can also remove the firewall rule, which turns
 * LAN off; a declined administrator prompt changes nothing and leaves the dialog open.
 */
export const LanResetModal: FC = () => {
  const { t } = useTranslation(["preferences", "common"]);
  const { alert, closeReset, edit, peers, pending, resetOpen, status } =
    useLanDevices();
  const [removeRule, setRemoveRule] = useState(false);

  const resetting = pending === "reset";
  const noPeers = status?.available === true && peers?.length === 0;

  function cancel() {
    if (!resetting) closeReset();
  }

  const changeRemoveRule: CheckboxProps["onChange"] = (event) => {
    setRemoveRule(event.target.checked);
  };

  function clearRemoveRule() {
    setRemoveRule(false);
  }

  async function reset() {
    const done = await edit("reset", async () => {
      await lanResetTrust(removeRule);
    });
    if (done) closeReset();
  }

  function body() {
    if (noPeers) return t("lanDevices.emptyTitle");
    if (!peers || alert?.code === "peerStoreUnreadable") {
      return t("lanDevices.resetUnreadableBody");
    }

    return t("lanDevices.resetBody", { count: peers.length });
  }

  return (
    <Modal
      afterClose={clearRemoveRule}
      cancelButtonProps={{ disabled: resetting }}
      cancelText={t("common:actions.cancel")}
      closable={!resetting}
      confirmLoading={resetting}
      okButtonProps={{ danger: true, disabled: noPeers && !removeRule }}
      okText={t("lanDevices.resetOk")}
      onCancel={cancel}
      onOk={reset}
      open={resetOpen}
      title={t("lanDevices.resetTitle")}
    >
      {body()}
      {status?.deviceKind === "pc" ? (
        <Checkbox
          checked={removeRule}
          className="mt-3"
          disabled={resetting}
          onChange={changeRemoveRule}
        >
          {t("lanDevices.resetFirewall")}
        </Checkbox>
      ) : null}
    </Modal>
  );
};
