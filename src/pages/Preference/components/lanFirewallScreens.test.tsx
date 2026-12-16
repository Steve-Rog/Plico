import type { ButtonProps, ModalProps } from "antd";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { lanResetTrust, lanRestart } from "@/commands";
import type { LanStatus, PairedDevice } from "@/types/lan";
import { LanAlert } from "./LanAlert";
import { LanFirewallModal } from "./LanFirewallModal";
import { LanResetModal } from "./LanResetModal";
import { type LanEdit, type LanRefusal, lanAlert } from "./lanPresentation";
import { PairedDevices } from "./PairedDevices";

const listening: LanStatus = {
  allowSensitive: false,
  available: true,
  deviceKind: "pc",
  deviceName: "Example PC",
  enabled: true,
  listening: true,
};

const devices = vi.hoisted(() => {
  return {
    alert: null as unknown,
    allowFirewall: vi.fn(),
    closeFirewall: vi.fn(),
    closeReset: vi.fn(),
    confirmReset: vi.fn(),
    edit: vi.fn(),
    explainFirewall: vi.fn(),
    firewallOpen: true,
    pairingTrigger: {},
    peers: [] as unknown[],
    pending: null as string | null,
    resetOpen: true,
    status: null as unknown,
  };
});
const checkbox = vi.hoisted(() => {
  return { ticked: false };
});
const recordButton = vi.hoisted(() => {
  return vi.fn<(props: ButtonProps) => void>();
});
const recordModal = vi.hoisted(() => {
  return vi.fn<(props: ModalProps) => void>();
});

// A static render cannot tick the box: its state, the only boolean one here, starts ticked.
vi.mock("react", async (importOriginal) => {
  const react = await importOriginal<typeof import("react")>();

  return {
    ...react,
    useState(initial: unknown) {
      return react.useState(initial === false ? checkbox.ticked : initial);
    },
  };
});

vi.mock("antd", async (importOriginal) => {
  const antd = await importOriginal<typeof import("antd")>();

  return {
    ...antd,
    Button: (props: ButtonProps) => {
      recordButton(props);
      return <antd.Button {...props} />;
    },
    Modal: (props: ModalProps) => {
      recordModal(props);
      return <div>{props.children}</div>;
    },
  };
});

vi.mock("@/commands", () => {
  return {
    lanOpenLocalNetworkSettings: vi.fn(),
    lanResetTrust: vi.fn(),
    lanRestart: vi.fn(),
  };
});

vi.mock("react-i18next", () => {
  return {
    useTranslation() {
      return {
        i18n: { language: "en-US" },
        t(key: string) {
          return key;
        },
      };
    },
  };
});

vi.mock("@/utils/is", () => {
  return { isMac: false };
});

vi.mock("./LanDevicesProvider", () => {
  return {
    useLanDevices() {
      return devices;
    },
  };
});

beforeEach(() => {
  vi.clearAllMocks();
  devices.status = listening;
  devices.peers = [];
  devices.pending = null;
  checkbox.ticked = false;
  devices.edit.mockImplementation(
    async (_action: LanEdit, invoke: () => Promise<void>) => {
      await invoke();
      return true;
    },
  );
});

describe("firewall alerts", () => {
  it("explains a missing rule before any administrator prompt", () => {
    const button = alertButton("firewallRuleMissing");
    click(button);

    expect(button?.children).toBe("lanDevices.firewall.continue");
    expect(devices.explainFirewall).toHaveBeenCalledOnce();
    expect(devices.allowFirewall).not.toHaveBeenCalled();
  });

  it("asks again after a declined prompt", () => {
    click(alertButton("firewallDeclined"));

    expect(devices.allowFirewall).toHaveBeenCalledOnce();
    expect(lanRestart).not.toHaveBeenCalled();
  });

  it("checks the firewall again when Windows blocks every connection", () => {
    click(alertButton("inboundBlocked"));

    expect(lanRestart).toHaveBeenCalledOnce();
    expect(devices.allowFirewall).not.toHaveBeenCalled();
  });

  it("only informs on a managed PC", () => {
    expect(alertButton("managed")).toBeUndefined();
  });

  it("keeps every action off while the administrator prompt is open", () => {
    devices.pending = "firewall";

    expect(alertButton("firewallRuleMissing")?.disabled).toBe(true);
    expect(alertButton("firewallDeclined")?.disabled).toBe(true);
  });
});

it("wires Continue to the administrator prompt and Cancel to closing", () => {
  const modal = renderModal(<LanFirewallModal onClosed={vi.fn()} />);

  expect(modal?.onOk).toBe(devices.allowFirewall);
  expect(modal?.onCancel).toBe(devices.closeFirewall);
});

describe("trust reset", () => {
  it("leaves the firewall rule alone unless asked", async () => {
    devices.peers = [{ deviceId: "test-peer" } as PairedDevice];
    const modal = renderModal(<LanResetModal />);
    expect(modal?.okButtonProps?.disabled).toBe(false);

    await modal?.onOk?.({} as never);

    expect(lanResetTrust).toHaveBeenCalledWith(false);
    expect(devices.closeReset).toHaveBeenCalledOnce();
  });

  it("stays open when the edit is refused", async () => {
    devices.edit.mockResolvedValue(false);
    await renderModal(<LanResetModal />)?.onOk?.({} as never);

    expect(devices.closeReset).not.toHaveBeenCalled();
  });

  it("has nothing to confirm without pairings until the rule is ticked", async () => {
    expect(renderModal(<LanResetModal />)?.okButtonProps?.disabled).toBe(true);

    checkbox.ticked = true;
    const modal = renderModal(<LanResetModal />);
    expect(modal?.okButtonProps?.disabled).toBe(false);

    await modal?.onOk?.({} as never);

    expect(lanResetTrust).toHaveBeenCalledWith(true);
  });

  it("offers the firewall rule only on Windows", () => {
    expect(renderToStaticMarkup(<LanResetModal />)).toContain(
      "lanDevices.resetFirewall",
    );

    devices.status = { ...listening, deviceKind: "mac" };
    expect(renderToStaticMarkup(<LanResetModal />)).not.toContain(
      "lanDevices.resetFirewall",
    );
  });

  it("is reachable on Windows with no pairings", () => {
    expect(emptyList()).toContain("lanDevices.reset");

    devices.status = { ...listening, deviceKind: "mac" };
    expect(emptyList()).not.toContain("lanDevices.reset");
  });
});

/** Renders the alert of one problem with LAN on and returns its only button. */
function alertButton(code: LanRefusal) {
  recordButton.mockClear();
  devices.alert = lanAlert(listening, code);
  renderToStaticMarkup(<LanAlert />);

  return recordButton.mock.calls[0]?.[0];
}

function click(button?: ButtonProps) {
  button?.onClick?.({} as never);
}

function renderModal(modal: ReactElement) {
  renderToStaticMarkup(modal);

  return recordModal.mock.lastCall?.[0];
}

function emptyList() {
  return renderToStaticMarkup(
    <PairedDevices scrollParent={{ current: null }} />,
  );
}
