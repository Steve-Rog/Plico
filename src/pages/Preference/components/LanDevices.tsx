import { Alert, Button, Spin } from "antd";
import type { FC, RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useLanDevices } from "./LanDevicesProvider";
import { LanSharing } from "./LanSharing";
import { PairedDevices } from "./PairedDevices";
import { PairingModal } from "./PairingModal";

interface LanDevicesProps {
  scrollParent: RefObject<HTMLDivElement | null>;
  showPeers: boolean;
  shouldReduceMotion: boolean;
  onCheckNetwork: () => void;
}

/** One Devices group, once its snapshots are there; `LanDevicesProvider` wraps the page. */
const LanDevices: FC<LanDevicesProps> = (props) => {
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

export default LanDevices;
