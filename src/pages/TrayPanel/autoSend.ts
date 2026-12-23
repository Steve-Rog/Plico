import type { PairedDevice } from "@/types/lan";

/** Whether new copies go to `peer` now: its saved choice counts only while sharing is on. */
export const sendsTo = (peer: PairedDevice, sharing: boolean) => {
  return sharing && peer.autoSend;
};

/**
 * The saved choices to change so that only `target` flips. With sharing off every device shows
 * as off: turning sharing on for one must not wake the choices saved for the others.
 */
export const autoSendChanges = (
  peers: PairedDevice[],
  sharing: boolean,
  target: PairedDevice,
) => {
  return peers.flatMap((peer) => {
    const current = sendsTo(peer, sharing);
    const wanted = peer.deviceId === target.deviceId ? !current : current;

    return peer.autoSend === wanted
      ? []
      : [{ autoSend: wanted, deviceId: peer.deviceId }];
  });
};
