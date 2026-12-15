import { Alert, Button, Spin } from "antd";
import type { FC, RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useLanDevices } from "./LanDevicesProvider";
import { LanSharing } from "./LanSharing";
import { PairedDevices } from "./PairedDevices";

interface LanDevicesProps {
  scrollParent: RefObject<HTMLDivElement | null>;
  showPeers: boolean;
}

/** Selects a Devices section once its required snapshots are available. */
const LanDevices: FC<LanDevicesProps> = (props) => {
  const { scrollParent, showPeers } = props;
  const { t } = useTranslation("preferences");
  const { status, statusFailed, peers, peersFailed, reload } = useLanDevices();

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

  return showPeers ? (
    <PairedDevices scrollParent={scrollParent} />
  ) : (
    <LanSharing />
  );
};

export default LanDevices;
