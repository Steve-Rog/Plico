import { Alert, Button, Empty } from "antd";
import { type FC, type RefObject, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import type { PairedDevice } from "@/types/lan";
import { cn } from "@/utils/cn";
import { LanAlert } from "./LanAlert";
import { useLanDevices } from "./LanDevicesProvider";
import { PeerRow } from "./PeerRow";

/** Stable Virtuoso key: the device ID, never the list index. */
const deviceKey = (_index: number, peer: PairedDevice) => {
  return peer.deviceId;
};

/** Footer hint with the action that opens the reset-trust confirmation. */
const ResetFooter: FC = () => {
  const { t } = useTranslation("preferences");
  const { confirmReset, pending, status } = useLanDevices();

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
      <span className="text-ant-secondary text-sm">
        {t("lanDevices.resetHint")}
      </span>
      <Button
        danger
        disabled={!status?.available || pending !== null}
        onClick={confirmReset}
        size="small"
        type="text"
      >
        {t("lanDevices.reset")}
      </Button>
    </div>
  );
};

/** Saved pairings: dimmed hint while LAN is off, empty state, virtual list and reset footer. */
export const PairedDevices: FC<{
  scrollParent: RefObject<HTMLDivElement | null>;
}> = (props) => {
  const { scrollParent } = props;
  const { i18n, t } = useTranslation("preferences");
  const { pairingTrigger, pairingUnavailable, peers, refused, status } =
    useLanDevices();
  const enabled = status?.enabled ?? false;
  const addLabel = t("schema.settings.lan.add.title");
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const dateFormat = useMemo(() => {
    return new Intl.DateTimeFormat(locale, { dateStyle: "medium" });
  }, [locale]);
  const orderedPeers = useMemo(() => {
    if (!peers) return null;

    return [...peers].sort((left, right) => {
      return left.name.localeCompare(right.name, locale);
    });
  }, [peers, locale]);

  if (!orderedPeers) return null;

  /** Supplies the virtual list with its visible peer row. */
  function renderPeer(_index: number, peer: PairedDevice) {
    return <PeerRow dateFormat={dateFormat} peer={peer} />;
  }

  return (
    <>
      {refused ? (
        <div className="px-4 pt-4">
          <LanAlert />
        </div>
      ) : null}
      {enabled && pairingUnavailable ? (
        <Alert
          className="mx-4 mt-4"
          showIcon
          title={t("lanDevices.pair.unavailable")}
          type="error"
        />
      ) : null}
      {!enabled ? (
        <p className="m-0 px-4 pt-4 text-ant-secondary text-sm">
          {t("lanDevices.offHint")}
        </p>
      ) : null}
      <div className={cn({ "opacity-65": !enabled })}>
        {orderedPeers.length === 0 ? (
          <Empty
            className="mx-4 my-6"
            description={
              <div>
                <div>{t("lanDevices.emptyTitle")}</div>
                {enabled ? <div>{t("lanDevices.emptyBody")}</div> : null}
              </div>
            }
            image={
              <i
                aria-hidden="true"
                className="i-lucide:monitor-smartphone text-ant-secondary text-lg"
              />
            }
            styles={{ image: { height: "auto" } }}
          >
            <Button {...pairingTrigger} type="primary">
              {addLabel}
            </Button>
          </Empty>
        ) : (
          <>
            <div className="flex justify-end border-ant-border-secondary border-b px-4 py-3">
              <Button {...pairingTrigger} size="small">
                {addLabel}
              </Button>
            </div>
            <Virtuoso
              computeItemKey={deviceKey}
              customScrollParent={scrollParent.current ?? void 0}
              data={orderedPeers}
              initialItemCount={1}
              itemContent={renderPeer}
            />
            <p className="m-0 px-4 py-3 text-ant-secondary text-sm">
              {t("lanDevices.autoSendDescription")}
            </p>
          </>
        )}
        {/* On Windows it also removes the firewall rule, with or without pairings. */}
        {orderedPeers.length > 0 || status?.deviceKind === "pc" ? (
          <ResetFooter />
        ) : null}
      </div>
    </>
  );
};
