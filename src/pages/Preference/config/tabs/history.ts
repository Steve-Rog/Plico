import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const ACTIONS = FORMER_PAGE_KEYWORDS.actions;

/** Lengths in days; a month is 30 days, as in the Rust cleanup. */
const RETENTION_PRESETS = [
  { amount: 1, value: "day" },
  { amount: 7, value: "week" },
  { amount: 30, value: "month" },
  { amount: 90, value: "threeMonths" },
  { amount: 180, value: "sixMonths" },
  { amount: 365, value: "year" },
  { amount: 0, value: "forever" },
];

const MAX_COUNT_PRESETS = [
  { amount: 500, value: "count500" },
  { amount: 1000, value: "count1000" },
  { amount: 5000, value: "count5000" },
  { amount: 10_000, value: "count10000" },
  { amount: 0, value: "unlimited" },
];

const DELETION_OPTIONS = [{ value: "ask" }, { value: "direct" }];
const PROTECTED_DELETION_OPTIONS = [{ value: "never" }, ...DELETION_OPTIONS];

/** Preferences tab "history": how long items stay and how they are deleted. */
export const historyTab: PreferenceTab = {
  id: "history",
  sections: [
    {
      id: "history",
      settings: [
        {
          control: {
            options: RETENTION_PRESETS,
            retention: true,
            suffixKey: "days",
            type: "preset",
          },
          id: "history.retention",
          keywords: ["retention", "cleanup", "history"],
          path: ["clipboard", "history", "retention"],
          value: (settings) => {
            return settings.clipboard.history.retention;
          },
        },
        {
          control: {
            options: MAX_COUNT_PRESETS,
            suffixKey: "items",
            type: "preset",
          },
          id: "history.maxCount",
          keywords: ["max", "count", "limit"],
          path: ["clipboard", "history", "maxCount"],
          value: (settings) => {
            return settings.clipboard.history.maxCount;
          },
        },
      ],
    },
    {
      id: "actions",
      settings: [
        {
          control: { options: DELETION_OPTIONS, type: "deletionRule" },
          id: "actions.deleteConfirm",
          keywords: ["delete", "confirm", ...ACTIONS],
          path: ["clipboard", "content", "deleteConfirm"],
          value: (settings) => {
            return settings.clipboard.content.deleteConfirm;
          },
        },
        {
          control: {
            allowSettingId: "actions.deleteFavoriteItems",
            options: PROTECTED_DELETION_OPTIONS,
            type: "deletionRule",
          },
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
          mergedInto: "actions.deleteFavoriteConfirm",
          path: ["clipboard", "content", "deleteFavoriteItems"],
          value: (settings) => {
            return settings.clipboard.content.deleteFavoriteItems;
          },
        },
        {
          control: { type: "switch" },
          disabledWhen: (settings) => {
            return !settings.clipboard.content.deleteFavoriteItems;
          },
          id: "actions.deleteFavoriteItemsOnlyInFavoriteGroup",
          keywords: ["delete", "favorite", "group", ...ACTIONS],
          parentId: "actions.deleteFavoriteConfirm",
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
        {
          control: {
            allowSettingId: "actions.deletePinnedItems",
            options: PROTECTED_DELETION_OPTIONS,
            type: "deletionRule",
          },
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
          mergedInto: "actions.deletePinnedConfirm",
          path: ["clipboard", "content", "deletePinnedItems"],
          value: (settings) => {
            return settings.clipboard.content.deletePinnedItems;
          },
        },
      ],
    },
    {
      advanced: true,
      id: "historyAdvanced",
      settings: [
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
  ],
};
