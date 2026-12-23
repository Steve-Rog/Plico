import { useUnmount } from "ahooks";
import {
  createContext,
  type FC,
  type PropsWithChildren,
  useContext,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { lanAllowFirewall, lanListPeers, lanStatus } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import type { LanStatus, PairedDevice } from "@/types/lan";
import { getMessageApi } from "@/utils/feedback";
import {
  type LanEdit,
  type LanRefusal,
  lanAlert,
  lanProblemFromError,
  refusalView,
} from "./lanPresentation";
import { useLanPairing } from "./useLanPairing";

const LanDevicesContext = createContext<ReturnType<
  typeof useLanDevicesState
> | null>(null);

/** Snapshots, refusal state and the edit lock of the mounted Devices page. */
function useLanDevicesState() {
  const { t } = useTranslation("preferences");
  const [status, setStatus] = useState<LanStatus | null>(null);
  const [peers, setPeers] = useState<PairedDevice[] | null>(null);
  const [refused, setRefused] = useState<LanRefusal>();
  const [pending, setPending] = useState<LanEdit | null>(null);
  const [firewallOpen, setFirewallOpen] = useState(false);
  const [resetOpen, setResetOpen] = useState(false);
  const [statusFailed, setStatusFailed] = useState(false);
  const [peersFailed, setPeersFailed] = useState(false);
  const [pairingReady, setPairingReady] = useState<boolean | null>(null);
  const statusRevision = useRef(0);
  const peersRevision = useRef(0);
  const editing = useRef(false);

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

  /** Refreshes saved peers without replacing a newer event snapshot. */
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

  const pairing = useLanPairing(showError);

  useTauriListen(
    TAURI_EVENT.LAN_PAIRING,
    ({ payload }) => {
      pairing.receiveSnapshot(payload);
      if (
        payload.state === "paired" ||
        payload.state === "failed" ||
        payload.state === "closed"
      ) {
        void loadPeers();
      }
    },
    setPairingReady,
  );

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, ({ payload }) => {
    if (payload.label === WINDOW_LABEL.PREFERENCE && !payload.visible) {
      pairing.close();
    }
  });

  const pairingAvailable =
    pairingReady === true &&
    status?.enabled === true &&
    status.available &&
    status.listening &&
    pending === null;
  const canPair = pairingAvailable && !pairing.closing;

  function openPairing() {
    if (canPair) pairing.open();
  }

  /** Serializes edits from this view and shows each refusal where `refusalView` says. */
  async function edit(action: LanEdit, invoke: () => Promise<void>) {
    if (editing.current) return false;

    editing.current = true;
    setRefused(void 0);
    setPending(action);
    try {
      await invoke();
      return true;
    } catch (error) {
      const problem = lanProblemFromError(error);
      const view = refusalView(action, problem);
      if (view === "firewallDialog") {
        setFirewallOpen(true);
      } else if (view === "alert") {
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

  function explainFirewall() {
    setFirewallOpen(true);
  }

  function closeFirewall() {
    setFirewallOpen(false);
  }

  /** Raises the administrator prompt, then turns LAN on. Only for a click on an explained action. */
  async function allowFirewall() {
    setFirewallOpen(false);
    await edit("firewall", lanAllowFirewall);
  }

  function confirmReset() {
    setResetOpen(true);
  }

  function closeReset() {
    setResetOpen(false);
  }

  function reload() {
    void loadStatus();
    void loadPeers();
  }

  return {
    alert: lanAlert(status, refused),
    allowFirewall,
    closeFirewall,
    closeReset,
    confirmReset,
    edit,
    explainFirewall,
    firewallOpen,
    pairing,
    // Not `disabled` while closing: the modal returns focus here. The delay hides brief closes.
    pairingTrigger: {
      "aria-disabled": pairing.closing || void 0,
      disabled: !pairingAvailable,
      loading: pairing.closing ? { delay: 200 } : false,
      onClick: openPairing,
    },
    pairingUnavailable: pairingReady === false,
    peers,
    peersFailed,
    pending,
    refused,
    reload,
    resetOpen,
    showError,
    status,
    statusFailed,
  };
}

/**
 * Reads the LAN snapshots and edit helpers of the enclosing Devices page; throws outside
 * `LanDevicesProvider`.
 */
export function useLanDevices() {
  const state = useContext(LanDevicesContext);
  if (!state) {
    throw new Error("Devices group rendered outside LanDevicesProvider");
  }

  return state;
}

/**
 * Loads LAN status and peers for the Devices page, once for all its groups (a second instance would
 * compete for the pairing window), and owns which dialog is open. It lives inside the page, which
 * keeps its data until its fade-out ends.
 */
export const LanDevicesProvider: FC<PropsWithChildren> = (props) => {
  const { children } = props;
  const state = useLanDevicesState();

  return (
    <LanDevicesContext.Provider value={state}>
      {children}
    </LanDevicesContext.Provider>
  );
};
