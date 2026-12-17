import type { PreferenceTab } from "../../types/preferences";

/** Preferences tab "devices": sharing over the local network and paired devices. */
export const devicesTab: PreferenceTab = {
  id: "devices",
  sections: [
    {
      id: "lanSharing",
      settings: [
        {
          control: { type: "switch" },
          id: "lan.enable",
          keywords: ["lan", "rete", "network", "mac", "pc"],
        },
        {
          control: { type: "switch" },
          id: "lan.allowSensitive",
          keywords: ["password", "token", "key", "chiave", "segreti", "secret"],
        },
      ],
    },
    {
      id: "pairedDevices",
      settings: [
        {
          control: { type: "action" },
          id: "lan.add",
          keywords: ["devices", "pairing", "abbina"],
        },
      ],
    },
  ],
};
