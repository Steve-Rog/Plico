import { useUnmount } from "ahooks";
import { Alert, Badge, Button, Empty, Popconfirm, Spin, Switch } from "antd";
import { type FC, type RefObject, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import {
  lanListPeers,
  lanOpenLocalNetworkSettings,
  lanRemovePeer,
  lanResetTrust,
  lanRestart,
  lanSetEnabled,
  lanSetReceive,
  lanStatus,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import type { LanProblem, LanStatus, PairedDevice } from "@/types/lan";
import { cn } from "@/utils/cn";
import { getMessageApi, getModalApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import {
  lanAlert,
  lanProblemFromError,
  needsPairingAgain,
} from "./lanPresentation";

interface LanDevicesProps {
  scrollParent: RefObject<HTMLDivElement | null>;
  showPeers: boolean;
}

const deviceKey = (_index: number, peer: PairedDevice) => {
  return peer.deviceId;
};

/** Renders the active Devices section from Rust snapshots and live LAN events. */
const LanDevices: FC<LanDevicesProps> = (props) => {
  const { scrollParent, showPeers } = props;
  const { i18n, t } = useTranslation(["preferences", "common"]);
  const [status, setStatus] = useState<LanStatus | null>(null);
  const [peers, setPeers] = useState<PairedDevice[] | null>(null);
  const [refused, setRefused] = useState<LanProblem>();
  const [pending, setPending] = useState<
    "enable" | "restart" | "receive" | "remove" | "reset" | null
  >(null);
  const [statusFailed, setStatusFailed] = useState(false);
  const [peersFailed, setPeersFailed] = useState(false);
  const statusRevision = useRef(0);
  const peersRevision = useRef(0);
  const editing = useRef(false);

  const alert = lanAlert(status, refused);
  const enabled = status?.enabled ?? false;
  const kind = status?.deviceKind ?? (isMac ? "mac" : "pc");
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const orderedPeers = useMemo(() => {
    if (!peers) return null;

    return [...peers].sort((left, right) => {
      return left.name.localeCompare(right.name, locale);
    });
  }, [peers, locale]);
  const enableLabel = t("schema.settings.lan.enable.title");
  const enableDescription = t("schema.settings.lan.enable.description");
  const addLabel = t("schema.settings.lan.add.title");
  const removeLabel = t("lanDevices.remove");
  const cancelLabel = t("common:actions.cancel");
  const dateFormat = new Intl.DateTimeFormat(locale, { dateStyle: "medium" });

  /** Shows the command's localized cause without logging command arguments or payloads. */
  function showError(error: unknown) {
    const message =
      error &&
      typeof error === "object" &&
      "message" in error &&
      typeof error.message === "string"
        ? error.message
        : t("lanDevices.unavailable");
    void getMessageApi().error(message);
  }

  /** An event delivered while the invoke is pending wins over its snapshot. */
  async function loadStatus() {
    const revision = ++statusRevision.current;
    try {
      const current = await lanStatus();
      if (revision !== statusRevision.current) return;
      setStatus(current);
      setStatusFailed(false);
    } catch (error) {
      if (revision !== statusRevision.current) return;
      setStatusFailed(true);
      showError(error);
    }
  }

  async function loadPeers() {
    const revision = ++peersRevision.current;
    try {
      const current = await lanListPeers();
      if (revision !== peersRevision.current) return;
      setPeers(current);
      setPeersFailed(false);
    } catch (error) {
      if (revision !== peersRevision.current) return;
      setPeersFailed(true);
      showError(error);
    }
  }

  useUnmount(() => {
    statusRevision.current += 1;
    peersRevision.current += 1;
  });

  useTauriListen(
    TAURI_EVENT.LAN_STATUS,
    ({ payload }) => {
      statusRevision.current += 1;
      setStatus(payload);
      setRefused(void 0);
    },
    loadStatus,
  );

  useTauriListen(
    TAURI_EVENT.LAN_PEERS,
    ({ payload }) => {
      peersRevision.current += 1;
      setPeers(payload);
    },
    loadPeers,
  );

  useTauriListen(TAURI_EVENT.LAN_PAIRING, ({ payload }) => {
    if (
      payload.state === "paired" ||
      payload.state === "failed" ||
      payload.state === "closed"
    ) {
      void loadPeers();
    }
  });

  /** Serializes edits from this view and surfaces typed refusals as the network alert. */
  async function edit(
    action: NonNullable<typeof pending>,
    invoke: () => Promise<void>,
  ) {
    if (editing.current) return false;

    editing.current = true;
    setPending(action);
    try {
      await invoke();
      return true;
    } catch (error) {
      const problem = lanProblemFromError(error);
      if (problem) {
        setRefused(problem);
      } else {
        showError(error);
      }
      return false;
    } finally {
      editing.current = false;
      setPending(null);
    }
  }

  async function changeEnabled(checked: boolean) {
    await edit("enable", async () => {
      await lanSetEnabled(checked);
    });
  }

  async function retry() {
    await edit("restart", lanRestart);
  }

  async function openSettings() {
    try {
      await lanOpenLocalNetworkSettings();
    } catch (error) {
      showError(error);
    }
  }

  async function confirmReset() {
    await getModalApi().confirm({
      cancelText: cancelLabel,
      content:
        peers && alert?.code !== "peerStoreUnreadable"
          ? t("lanDevices.resetBody", { count: peers.length })
          : t("lanDevices.resetUnreadableBody"),
      okButtonProps: { danger: true },
      okText: t("lanDevices.resetOk"),
      async onOk() {
        const saved = await edit("reset", lanResetTrust);
        if (!saved) throw new Error(t("lanDevices.unavailable"));
      },
      title: t("lanDevices.resetTitle"),
    });
  }

  function renderAlert() {
    if (!alert) return null;

    const code = alert.code;
    const canRetry = code === "notListening" || code === "localNetworkDenied";
    const body = t(`lanDevices.alerts.${code}.body`, { defaultValue: "" });
    const hasAction = canRetry || code === "peerStoreUnreadable";

    return (
      <Alert
        className="mb-4"
        description={
          body || hasAction ? (
            <>
              {body}
              {hasAction ? (
                <div className="mt-2 flex flex-wrap gap-2">
                  {code === "localNetworkDenied" && isMac ? (
                    <Button onClick={openSettings} size="small">
                      {t("lanDevices.openSettings")}
                    </Button>
                  ) : null}
                  {canRetry ? (
                    <Button
                      disabled={pending !== null}
                      loading={pending === "restart"}
                      onClick={retry}
                      size="small"
                    >
                      {t("lanDevices.retry")}
                    </Button>
                  ) : (
                    <Button
                      danger
                      disabled={pending !== null}
                      onClick={confirmReset}
                      size="small"
                    >
                      {t("lanDevices.reset")}
                    </Button>
                  )}
                </div>
              ) : null}
            </>
          ) : (
            void 0
          )
        }
        showIcon
        title={t(`lanDevices.alerts.${code}.title`)}
        type={alert.type}
      />
    );
  }

  function renderPeer(_index: number, peer: PairedDevice) {
    const repair = needsPairingAgain(peer);
    const editable = enabled && status?.available && pending === null;

    async function changeReceive(checked: boolean) {
      await edit("receive", async () => {
        await lanSetReceive(peer.deviceId, checked);
      });
    }

    async function remove() {
      const removed = await edit("remove", async () => {
        await lanRemovePeer(peer.deviceId);
      });
      if (removed)
        void getMessageApi().success(
          t("lanDevices.removed", { name: peer.name }),
        );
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
              enabled && peer.online
                ? "lanDevices.online"
                : "lanDevices.offline",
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
          <Button disabled size="small">
            {t("lanDevices.repair")}
          </Button>
        ) : (
          <div className="flex items-center gap-2 text-sm">
            {t("lanDevices.receive")}
            <Switch
              aria-label={t("lanDevices.receiveLabel", { name: peer.name })}
              checked={peer.receiveEnabled}
              disabled={!editable}
              onChange={changeReceive}
              size="small"
            />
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
          <Button danger disabled={!editable} size="small" type="text">
            {removeLabel}
          </Button>
        </Popconfirm>
      </div>
    );
  }

  function reload() {
    void loadStatus();
    void loadPeers();
  }

  if (
    (!status && statusFailed) ||
    (showPeers && !orderedPeers && peersFailed)
  ) {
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

  if (!status || (showPeers && !orderedPeers)) {
    return (
      <div className="flex justify-center p-4">
        <Spin />
      </div>
    );
  }

  if (showPeers && orderedPeers) {
    return (
      <>
        {refused ? <div className="px-4 pt-4">{renderAlert()}</div> : null}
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
              <Button disabled type="primary">
                {addLabel}
              </Button>
            </Empty>
          ) : (
            <>
              <div className="flex justify-end border-ant-border-secondary border-b px-4 py-3">
                <Button disabled size="small">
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
              <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
                <span className="text-ant-secondary text-sm">
                  {t("lanDevices.resetHint")}
                </span>
                <Button
                  danger
                  disabled={!status.available || pending !== null}
                  onClick={confirmReset}
                  size="small"
                  type="text"
                >
                  {t("lanDevices.reset")}
                </Button>
              </div>
            </>
          )}
        </div>
      </>
    );
  }

  return (
    <div className="p-4">
      {renderAlert()}
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="font-medium">{enableLabel}</div>
          <p
            className="m-0 text-ant-secondary text-sm"
            id="lan-enable-description"
          >
            {enableDescription}
          </p>
        </div>
        <Switch
          aria-describedby="lan-enable-description"
          aria-label={enableLabel}
          checked={enabled && alert?.code !== "firewallRuleMissing"}
          disabled={
            !status.available || alert?.blocksSwitch || pending !== null
          }
          loading={pending === "enable"}
          onChange={changeEnabled}
        />
      </div>
      {enabled ? (
        <div className="mt-4 flex items-center justify-between gap-4 border-ant-border-secondary border-t pt-4">
          <div className="min-w-0">
            <div className="font-medium">
              {t(`lanDevices.thisDevice.${kind}`)}
            </div>
            <div className="break-all text-ant-secondary text-sm">
              {t("lanDevices.visibleAs", { name: status.deviceName })}
            </div>
          </div>
          {status.listening && !alert ? (
            <Badge status="success" text={t("lanDevices.active")} />
          ) : null}
        </div>
      ) : null}
    </div>
  );
};

export default LanDevices;
