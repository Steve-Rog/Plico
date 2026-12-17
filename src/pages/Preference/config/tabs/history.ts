import { AUTOMATIC_PINBOARDS_SETTING_ID } from "../../constants";
import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const ACTIONS = FORMER_PAGE_KEYWORDS.actions;

/** Preferences tab "history": how long items stay, how they are deleted and grouped. */
export const historyTab: PreferenceTab = {
  id: "history",
  sections: [
    {
      id: "history",
      settings: [
        {
          control: { type: "retention" },
          id: "history.retention",
          keywords: ["retention", "cleanup", "history"],
          path: ["clipboard", "history", "retention"],
          value: (settings) => {
            return settings.clipboard.history.retention;
          },
        },
        {
          control: { min: 0, suffixKey: "items", type: "number" },
          id: "history.maxCount",
          keywords: ["max", "count", "limit"],
          path: ["clipboard", "history", "maxCount"],
          value: (settings) => {
            return settings.clipboard.history.maxCount;
          },
        },
        {
          control: { min: 0, suffixKey: "hours", type: "number" },
          id: "history.cleanupIntervalHours",
          keywords: ["cleanup", "interval", "schedule"],
          path: ["clipboard", "history", "cleanupIntervalHours"],
          value: (settings) => {
            return settings.clipboard.history.cleanupIntervalHours;
          },
        },
      ],
    },
    {
      id: "actions",
      settings: [
        {
          control: { type: "switch" },
          id: "actions.deleteConfirm",
          keywords: ["delete", "confirm", ...ACTIONS],
          path: ["clipboard", "content", "deleteConfirm"],
          value: (settings) => {
            return settings.clipboard.content.deleteConfirm;
          },
        },
        {
          control: { type: "switch" },
          id: "actions.deleteFavoriteConfirm",
          keywords: ["delete", "favorite", "confirm", ...ACTIONS],
          path: ["clipboard", "content", "deleteFavoriteConfirm"],
          value: (settings) => {
            return settings.clipboard.content.deleteFavoriteConfirm;
          },
        },
        {
          control: { type: "switch" },
          id: "actions.deleteFavoriteItems",
          keywords: ["delete", "favorite", "allow", ...ACTIONS],
          path: ["clipboard", "content", "deleteFavoriteItems"],
          value: (settings) => {
            return settings.clipboard.content.deleteFavoriteItems;
          },
        },
        {
          control: { type: "switch" },
          id: "actions.deletePinnedConfirm",
          keywords: ["delete", "pinned", "pin", "confirm", ...ACTIONS],
          path: ["clipboard", "content", "deletePinnedConfirm"],
          value: (settings) => {
            return settings.clipboard.content.deletePinnedConfirm;
          },
        },
        {
          control: { type: "switch" },
          id: "actions.deletePinnedItems",
          keywords: ["delete", "pinned", "pin", "allow", ...ACTIONS],
          path: ["clipboard", "content", "deletePinnedItems"],
          value: (settings) => {
            return settings.clipboard.content.deletePinnedItems;
          },
        },
        {
          control: { type: "switch" },
          id: "actions.deleteFavoriteItemsOnlyInFavoriteGroup",
          keywords: ["delete", "favorite", "group", ...ACTIONS],
          path: [
            "clipboard",
            "content",
            "deleteFavoriteItemsOnlyInFavoriteGroup",
          ],
          value: (settings) => {
            return settings.clipboard.content
              .deleteFavoriteItemsOnlyInFavoriteGroup;
          },
        },
      ],
    },
    {
      id: "groups",
      settings: [
        {
          control: { type: "action" },
          id: "organizing.customGroups",
          keywords: ["group", "folder", "organize"],
        },
        {
          control: { type: "switch" },
          id: "organizing.autoFavorite",
          keywords: ["note", "favorite", "auto"],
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
          ],
        },
      ],
    },
  ],
};
