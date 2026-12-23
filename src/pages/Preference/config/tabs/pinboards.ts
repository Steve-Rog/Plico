import { AUTOMATIC_PINBOARDS_SETTING_ID } from "../../constants";
import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const HISTORY = FORMER_PAGE_KEYWORDS.history;

/** Preferences tab "pinboards": pinboards, favorites and the automatic rules. */
export const pinboardsTab: PreferenceTab = {
  id: "pinboards",
  sections: [
    {
      id: "groups",
      settings: [
        {
          control: { type: "action" },
          id: "organizing.customGroups",
          keywords: ["group", "folder", "organize", ...HISTORY],
        },
        {
          control: { type: "switch" },
          id: "organizing.autoFavorite",
          keywords: ["note", "favorite", "auto", ...HISTORY],
          path: ["clipboard", "content", "autoFavorite"],
          value: (settings) => {
            return settings.clipboard.content.autoFavorite;
          },
        },
      ],
    },
    {
      id: "automaticPinboards",
      settings: [
        {
          control: { type: "action" },
          id: AUTOMATIC_PINBOARDS_SETTING_ID,
          keywords: [
            "automatic",
            "pinboard",
            "folder",
            "group",
            "rule",
            "source",
            "app",
            ...HISTORY,
          ],
        },
      ],
    },
  ],
};
