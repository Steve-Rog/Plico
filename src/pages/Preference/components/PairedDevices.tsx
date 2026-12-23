import { Alert, Button } from "antd";
import { type FC, type RefObject, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import type { PairedDevice } from "@/types/lan";
import { cn } from "@/utils/cn";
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
    <div className="flex flex-wrap items-center justify-center gap-x-1 px-1 pt-3">
      <span className="text-ant-secondary text-xs">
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

/** Saved pairings: dimmed hint while LAN is off, empty state, device cards, pairing and reset. */
export const PairedDevices: FC<{
  scrollParent: RefObject<HTMLDivElement | null>;
}> = (props) => {
  const { scrollParent } = props;
  const { i18n, t } = useTranslation("preferences");
  const { pairingTrigger, pairingUnavailable, peers, status } = useLanDevices();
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
      {enabled && pairingUnavailable ? (
        <Alert
          className="mb-3"
          showIcon
          title={t("lanDevices.pair.unavailable")}
          type="error"
        />
      ) : null}
      {!enabled ? (
        <p className="m-0 px-1 pb-3 text-ant-secondary text-sm">
          {t("lanDevices.offHint")}
        </p>
      ) : null}
      <div className={cn({ "opacity-65": !enabled })}>
        {orderedPeers.length === 0 ? (
          <div className="flex flex-col items-center gap-3 rounded-2 border border-ant-border border-dashed px-4 py-8 text-center">
            <div
              aria-hidden="true"
              className="flex items-center gap-3 text-2xl text-ant-secondary"
            >
              <i className="i-lucide:laptop" />
              <i className="i-lucide:arrow-left-right text-ant-primary text-base" />
              <i className="i-lucide:monitor" />
            </div>
            <div>
              <div className="font-medium">{t("lanDevices.emptyTitle")}</div>
              {enabled ? (
                <div className="text-ant-secondary text-sm">
                  {t("lanDevices.emptyBody")}
                </div>
              ) : null}
            </div>
            <Button {...pairingTrigger} type="primary">
              {addLabel}
            </Button>
          </div>
        ) : (
          <>
            <Virtuoso
              computeItemKey={deviceKey}
              customScrollParent={scrollParent.current ?? void 0}
              data={orderedPeers}
              initialItemCount={1}
              itemContent={renderPeer}
            />
            <Button
              {...pairingTrigger}
              block
              className="h-11"
              icon={<i className="i-lucide:plus text-base" />}
              type="dashed"
            >
              {addLabel}
            </Button>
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
