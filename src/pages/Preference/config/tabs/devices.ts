import type { PreferenceTab } from "../../types/preferences";

export const devicesTab: PreferenceTab = {
  icon: "i-lucide:monitor-smartphone",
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
