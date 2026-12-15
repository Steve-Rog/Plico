import { Modal } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { useLanDevices } from "./LanDevicesProvider";

interface LanFirewallModalProps {
  onClosed: () => void;
}

/** Explains the Windows Firewall rule before "Continue" raises the administrator prompt. */
export const LanFirewallModal: FC<LanFirewallModalProps> = (props) => {
  const { onClosed } = props;
  const { t } = useTranslation(["preferences", "common"]);
  const { allowFirewall, closeFirewall, firewallOpen } = useLanDevices();

  return (
    <Modal
      afterClose={onClosed}
      cancelText={t("common:actions.cancel")}
      okText={t("lanDevices.firewall.continue")}
      onCancel={closeFirewall}
      onOk={allowFirewall}
      open={firewallOpen}
      title={t("lanDevices.firewall.title")}
    >
      {t("lanDevices.firewall.body")}
    </Modal>
  );
};
