import { Alert, Button, Spin } from "antd";
import type { FC, RefObject } from "react";
import { useTranslation } from "react-i18next";
import { LanDevicesProvider, useLanDevices } from "./LanDevicesProvider";
import { LanResetModal } from "./LanResetModal";
import { LanSharing } from "./LanSharing";
import { PairedDevices } from "./PairedDevices";
import { PairingModal } from "./PairingModal";

interface LanDevicesProps {
  scrollParent: RefObject<HTMLDivElement | null>;
  showPeers: boolean;
  shouldReduceMotion: boolean;
  onCheckNetwork: () => void;
}

/** Selects a Devices section once its required snapshots are available. */
const LanDevicesContent: FC<LanDevicesProps> = (props) => {
  const { scrollParent, showPeers, shouldReduceMotion, onCheckNetwork } = props;
  const { t } = useTranslation("preferences");
  const { alert, status, statusFailed, peers, peersFailed, reload, pairing } =
    useLanDevices();

  if ((!status && statusFailed) || (showPeers && !peers && peersFailed)) {
    return (
      <div className="p-4">
        <Alert
          action={
            <Button onClick={reload} size="small">
              {t("lanDevices.retry")}
            </Button>
          }
          showIcon
          title={t("lanDevices.unavailable")}
          type="error"
        />
      </div>
    );
  }

  if (!status || (showPeers && !peers)) {
    return (
      <div className="flex justify-center p-4">
        <Spin />
      </div>
    );
  }

  if (!showPeers || !peers) return <LanSharing />;

  return (
    <>
      <PairedDevices scrollParent={scrollParent} />
      <PairingModal
        alert={alert}
        onCheckNetwork={onCheckNetwork}
        pairing={pairing}
        peers={peers}
        shouldReduceMotion={shouldReduceMotion}
        status={status}
      />
    </>
  );
};

/** One Devices section with its own LAN state; Preferences shows one section at a time. */
const LanDevices: FC<LanDevicesProps> = (props) => {
  return (
    <LanDevicesProvider>
      <LanDevicesContent {...props} />
      <LanResetModal />
    </LanDevicesProvider>
  );
};

export default LanDevices;
