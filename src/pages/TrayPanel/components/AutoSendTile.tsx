import { Dropdown, type MenuProps } from "antd";
import { type FC, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  lanListPeers,
  lanSetAutoSend,
  lanSetEnabled,
  lanStatus,
  openPreferenceWithHighlight,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriSnapshot } from "@/hooks/useTauriSnapshot";
import type { LanStatus, PairedDevice } from "@/types/lan";
import { log } from "@/utils/log";
import { autoSendChanges, sendsTo } from "../autoSend";
import QuickTile from "./QuickTile";

/** Where Preferences pairs devices and explains why sharing cannot run. */
const LAN_SETTING_ID = "lan.enable";

/**
 * Automatic sending of new copies: a switch with one paired device, a list to pick from with
 * more, the way to Preferences with none.
 */
const AutoSendTile: FC = () => {
  const { t } = useTranslation("clipboard");
  const [status, setStatus] = useState<LanStatus>();
  const [peers, setPeers] = useState<PairedDevice[]>([]);
  const busyRef = useRef(false);

  useTauriSnapshot(TAURI_EVENT.LAN_STATUS, lanStatus, setStatus);
  useTauriSnapshot(TAURI_EVENT.LAN_PEERS, lanListPeers, setPeers);

  const enabled = status?.enabled ?? false;
  const receivers = peers.filter((peer) => {
    return sendsTo(peer, enabled);
  });

  const openDevices = async () => {
    try {
      await openPreferenceWithHighlight(LAN_SETTING_ID);
    } catch {
      // `call` already reported the reason.
    }
  };

  const toggle = async (peer: PairedDevice) => {
    if (busyRef.current) return;
    busyRef.current = true;

    try {
      for (const change of autoSendChanges(peers, enabled, peer)) {
        await lanSetAutoSend(change.deviceId, change.autoSend);
      }
      if (!enabled) await lanSetEnabled(true);
    } catch (error) {
      log.warn("change automatic sending failed", error);
      // Preferences shows the reason and how to fix it (firewall, permissions).
      await openDevices();
    } finally {
      busyRef.current = false;
    }
  };

  const [first] = peers;
  const label = t("trayPanel.autoSend");
  const active = receivers.length > 0;

  if (peers.length > 1) {
    const chooseDevice: MenuProps["onClick"] = ({ key }) => {
      const peer = peers.find((candidate) => {
        return candidate.deviceId === key;
      });
      if (peer) void toggle(peer);
    };
    let hint = t("trayPanel.autoSendChoose");
    if (receivers.length === 1) hint = receivers[0].name;
    if (receivers.length > 1) {
      hint = t("trayPanel.autoSendDevices", { count: receivers.length });
    }

    return (
      <Dropdown
        menu={{
          items: peers.map((peer) => {
            return { key: peer.deviceId, label: peer.name };
          }),
          multiple: true,
          onClick: chooseDevice,
          selectable: true,
          selectedKeys: receivers.map((peer) => {
            return peer.deviceId;
          }),
        }}
        placement="topRight"
        trigger={["click"]}
      >
        <QuickTile
          active={active}
          hint={hint}
          icon="i-lucide:send"
          label={label}
        />
      </Dropdown>
    );
  }

  const handleClick = () => {
    void (first ? toggle(first) : openDevices());
  };

  return (
    <QuickTile
      active={active}
      hint={first ? first.name : t("trayPanel.autoSendNone")}
      icon="i-lucide:send"
      label={label}
      onClick={handleClick}
    />
  );
};

export default AutoSendTile;
