import type { ButtonProps } from "antd";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, expect, it, vi } from "vitest";
import type { DeviceId, PairedDevice } from "@/types/lan";
import { PairedDevices } from "./PairedDevices";

const devices = vi.hoisted(() => {
  return {
    pairingTrigger: {
      "aria-disabled": void 0 as boolean | undefined,
      disabled: false,
      loading: false,
      onClick: vi.fn(),
    },
    peers: [] as PairedDevice[],
    status: { available: true, deviceKind: "mac", enabled: true },
  };
});
const recordButton = vi.hoisted(() => {
  return vi.fn<(props: ButtonProps) => void>();
});

vi.mock("antd", async (importOriginal) => {
  const antd = await importOriginal<typeof import("antd")>();

  return {
    ...antd,
    Button: (props: ButtonProps) => {
      recordButton(props);
      return <antd.Button {...props} />;
    },
  };
});

vi.mock("@/commands", () => {
  return {
    lanRemovePeer: vi.fn(),
    lanSetAutoSend: vi.fn(),
    lanSetReceive: vi.fn(),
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
  return { isMac: true };
});

vi.mock("./LanDevicesProvider", () => {
  return {
    useLanDevices() {
      return devices;
    },
  };
});

const peer: PairedDevice = {
  autoSend: false,
  deviceId: "test-peer" as DeviceId,
  name: "Test PC",
  online: true,
  pairedAt: "2026-01-01T00:00:00Z",
  receiveEnabled: true,
  recognized: true,
};

beforeEach(() => {
  vi.clearAllMocks();
});

it.each([
  { label: "schema.settings.lan.add.title", name: "empty state", peers: [] },
  {
    label: "schema.settings.lan.add.title",
    name: "list header",
    peers: [peer],
  },
  {
    label: "lanDevices.repair",
    name: "unrecognized peer",
    peers: [{ ...peer, recognized: false }],
  },
])("opens pairing from the $name and disables it when unavailable", (entry) => {
  devices.peers = entry.peers;
  devices.pairingTrigger.disabled = false;
  devices.pairingTrigger.loading = false;
  devices.pairingTrigger["aria-disabled"] = void 0;
  renderToStaticMarkup(<PairedDevices scrollParent={{ current: null }} />);

  const button = pairingButton(entry.label);
  expect(button?.disabled).toBe(false);
  expect(button?.onClick).toBe(devices.pairingTrigger.onClick);

  recordButton.mockClear();
  devices.pairingTrigger.disabled = true;
  renderToStaticMarkup(<PairedDevices scrollParent={{ current: null }} />);
  expect(pairingButton(entry.label)?.disabled).toBe(true);

  recordButton.mockClear();
  devices.pairingTrigger.disabled = false;
  devices.pairingTrigger.loading = true;
  devices.pairingTrigger["aria-disabled"] = true;
  renderToStaticMarkup(<PairedDevices scrollParent={{ current: null }} />);
  expect(pairingButton(entry.label)).toMatchObject({
    "aria-disabled": true,
    disabled: false,
    loading: true,
  });
});

function pairingButton(label: string) {
  return recordButton.mock.calls.find(([props]) => {
    return props.children === label;
  })?.[0];
}
